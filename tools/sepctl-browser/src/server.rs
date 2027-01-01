//! 本地静态服务器（ARCH §4.2）。
//!
//! 用 `tiny_http` 而不是 `axum`：依赖树 3 个 vs 50+，同步阻塞模型放一个
//! `std::thread` 就够，也不会和 chromiumoxide 的事件循环争同一个 tokio runtime 的 worker。
//!
//! **接收与响应必须解耦**（2026-12-25 实测教训）：`tiny_http` 的响应写入发生在调用
//! `recv_timeout` 的线程里。旧实现用 8 个 worker「既收又写」，一旦若干客户端读响应慢
//! （浏览器 6 个 target × 每 target 6 连接，CI 2 vCPU 上网络服务线程被 CPU 挤占），
//! 8 个 worker 全部卡在 `write` 上，后续已解析好的请求留在消息队列里没人取——
//! 浏览器侧表现为 15–19 个「在途未响应请求」（含阻塞渲染的 `components.css`），
//! 文档停在 `readyState=interactive`。回归测试 `stalled_reader_does_not_block_other_requests`
//! 在旧实现上 30 s 拿不到任何响应，修复后 <1 s 全部 200。
//! 现在的模型：N 个接收 worker 只 `recv` 并派发；每个请求在自己的线程里读文件 +
//! 写响应，写阻塞只影响它自己。派发上限 `MAX_HANDLERS` 是背压闸门，防止极端情况下
//! 线程暴涨；达到上限时才退回「在接收线程内处理」。
//!
//! 四条硬约束（缺一条就会制造假红或假绿）：
//!   1. **禁止路径穿越**：percent-decode 后交给 `safe_relative_path`，只接受
//!      `Component::Normal`（拒绝 `..`/`.`、盘符前缀、反斜杠、控制字符与冒号），
//!      并确认 `root.join` 仍在根内；否则直接 400。先解码再判断，否则
//!      `%2e%2e%2f`、`%5c`、`%3a` 能绕过。
//!   2. `Range: bytes=a-b` 必须 206：字体/大文件在部分场景会被中断，制造假 `loadingFailed`。
//!   3. 未知扩展名 → `application/octet-stream`，并把路径记进 `mime_fallbacks`。
//!   4. 404 必须是**真 404 状态**（不返回 200 的页面）——我们要抓的正是"索引缺失导致的 404"。

use sepctl_core::mime;
use sepctl_core::sitecheck::safe_relative_path;
use std::io::Cursor;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use tiny_http::{Header, Method, Request, Response, Server, StatusCode};

/// 接收 worker 数（只做 `recv` + 派发，不做写响应）。
///
/// 8 个是「同时排队的请求」而不是「同时处理的请求」：真正的写由每请求线程完成，
/// 所以这个数字不再限制并发响应数，只影响「一轮能取走多少已到达的请求」。
pub const RECV_WORKERS: usize = 8;

/// 同时在处理的请求上限（背压闸门）。
///
/// 取值依据：浏览器侧对同一主机最多 ~6 连接/target × 并发 target。`--concurrency`
/// 上限 16，按每 target 12 个在途连接算 192 是理论峰值；再留一倍余量取 256，
/// 单机线程栈 2 MB/线程 → 最坏 512 MB 虚拟地址（Windows 64 位上不是问题）。
/// 超过上限时退回接收线程内同步处理：**慢，但不会丢**。
pub const MAX_HANDLERS: usize = 256;

/// 派发闸门：控制「已派发但未完成」的请求数。
#[derive(Debug, Default)]
struct InFlight {
    /// 正在处理的请求数。
    active: Mutex<usize>,
}

impl InFlight {
    /// 尝试占用一个名额；已满返回 `false`（调用方应改为就地处理）。
    fn try_acquire(&self) -> bool {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *active >= MAX_HANDLERS {
            return false;
        }
        *active = active.saturating_add(1);
        true
    }

    /// 归还名额。
    fn release(&self) {
        let mut active = self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *active = active.saturating_sub(1);
    }

    /// 当前在处理的请求数（测试与诊断用）。
    fn active(&self) -> usize {
        *self
            .active
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// 一次请求的结果，用于报告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    /// 请求路径（已解码）。
    pub path: String,
    /// 响应状态码。
    pub status: u16,
    /// 实际返回的 Content-Type。
    pub content_type: String,
    /// 是否用了兜底 MIME。
    pub mime_fallback: bool,
}

/// 服务器的共享状态。
#[derive(Debug)]
pub struct ServerState {
    /// 命中兜底 MIME 的路径（按出现顺序去重）。
    pub mime_fallbacks: Mutex<Vec<String>>,
    /// 请求计数。
    pub requests: AtomicUsize,
    /// 收到的请求（按去查询串的路径计数，供报告诊断请求是否到达服务器）。
    pub received: Mutex<std::collections::BTreeMap<String, usize>>,
    /// `respond` 写响应失败次数。
    pub respond_errors: AtomicUsize,
    /// 停机标志。
    pub stop: AtomicBool,
}

impl Default for ServerState {
    fn default() -> Self {
        Self {
            mime_fallbacks: Mutex::new(Vec::new()),
            requests: AtomicUsize::new(0),
            received: Mutex::new(std::collections::BTreeMap::new()),
            respond_errors: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        }
    }
}

/// 一个绑定好的静态服务器。
pub struct StaticServer {
    /// 监听地址（`127.0.0.1:<port>`）。
    pub address: SocketAddr,
    /// 共享状态。
    pub state: Arc<ServerState>,
    /// 服务根目录。
    pub root: PathBuf,
    server: Arc<Server>,
    /// 派发闸门（Drop 时要等它清空，否则进程退出时半截响应会被截断）。
    in_flight: Arc<InFlight>,
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl StaticServer {
    /// 在 `127.0.0.1:port` 上启动，服务 `root`。
    ///
    /// 端口被占用时**直接报错**而不自动换端口：`--build` 会把 `base_url` 写成
    /// `http://127.0.0.1:<port>/`，端口一变产物里的绝对 URL 就全错了（ARCH §4.7）。
    ///
    /// # Errors
    ///
    /// 服务根目录不存在、监听地址非法或端口无法绑定时返回错误。
    pub fn start(root: &Path, port: u16) -> Result<Self, String> {
        if !root.is_dir() {
            return Err(format!("服务根目录不存在或不是目录：{}", root.display()));
        }
        let address: SocketAddr = format!("127.0.0.1:{port}")
            .parse()
            .map_err(|error| format!("监听地址不合法：{error}"))?;
        let server = Server::http(address)
            .map_err(|error| format!("无法在 {address} 启动静态服务器（端口被占用？）：{error}"))?;
        let bound = server.server_addr().to_ip().unwrap_or(address);
        let state = Arc::new(ServerState::default());
        let root = root.to_path_buf();
        let server = Arc::new(server);
        let in_flight = Arc::new(InFlight::default());
        let mut workers = Vec::new();
        // 接收线程**只 recv + 派发**：响应写在每请求线程里，所以慢客户端无法把
        // 接收循环堵住（旧 8 worker 模型的核心缺陷，见模块注释与回归测试）。
        for _ in 0..RECV_WORKERS {
            let server = Arc::clone(&server);
            let state = Arc::clone(&state);
            let root = root.clone();
            let in_flight = Arc::clone(&in_flight);
            workers.push(std::thread::spawn(move || {
                loop {
                    if state.stop.load(Ordering::Relaxed) {
                        break;
                    }
                    match server.recv_timeout(std::time::Duration::from_millis(100)) {
                        Ok(Some(request)) => {
                            // 背压闸门：名额用尽时就地处理（慢但不丢请求）。
                            if in_flight.try_acquire() {
                                let root = root.clone();
                                let state = Arc::clone(&state);
                                let in_flight = Arc::clone(&in_flight);
                                std::thread::spawn(move || {
                                    handle(&root, &state, request);
                                    in_flight.release();
                                });
                            } else {
                                handle(&root, &state, request);
                            }
                        }
                        Ok(None) => {}
                        Err(_) => break,
                    }
                }
            }));
        }
        Ok(Self {
            address: bound,
            state,
            root,
            server,
            in_flight,
            workers,
        })
    }

    /// 服务根目录的 `base_url`（供 `--build` 使用）。
    #[must_use]
    pub fn base_url(&self) -> String {
        format!("http://{}/", self.address)
    }

    /// 当前记录的 MIME fallback 列表。
    #[must_use]
    pub fn mime_fallbacks(&self) -> Vec<String> {
        self.state
            .mime_fallbacks
            .lock()
            .map_or_default(|guard| guard.clone())
    }

    /// 按去查询串路径统计的已收请求数。
    #[must_use]
    pub fn received(&self) -> std::collections::BTreeMap<String, usize> {
        self.state
            .received
            .lock()
            .map_or_default(|guard| guard.clone())
    }

    /// `respond` 写响应失败次数。
    #[must_use]
    pub fn respond_errors(&self) -> usize {
        self.state.respond_errors.load(Ordering::Relaxed)
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        self.state.stop.store(true, Ordering::Relaxed);
        self.server.unblock();
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        // 接收线程已经停；等在处理的响应收尾。Drop 后立刻删产物目录/关 Chrome 的
        // 场景里，这一步保证不会把「写了一半的响应」当成服务器故障。
        // 用「短暂持锁读一次 + sleep」轮询而不是 `wait_timeout`：只关心最终归零，
        // 不需要精确唤醒，省掉 PoisonError 的嵌套处理。
        let started = std::time::Instant::now();
        let timeout = std::time::Duration::from_secs(5);
        while self.in_flight.active() > 0 && started.elapsed() < timeout {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// URL 解码（只处理 `%XX`；不解码 `%2F` 的意义在于——解码后仍会走 `..` 检查，
/// 所以这里直译也不会放过穿越，只是别让 `%2e` 之类绕过字符串比较）。
#[must_use]
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while let Some(&byte) = bytes.get(index) {
        let digit = |offset: usize| -> Option<u8> {
            bytes
                .get(index.saturating_add(offset))
                .copied()
                .and_then(|value| char::from(value).to_digit(16))
                .and_then(|digit| u8::try_from(digit).ok())
        };
        if byte == b'%'
            && let (Some(high), Some(low)) = (digit(1), digit(2))
            && let Some(value) = high
                .checked_mul(16)
                .and_then(|value| value.checked_add(low))
        {
            out.push(value);
            index = index.saturating_add(3);
            continue;
        }
        out.push(byte);
        index = index.saturating_add(1);
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 把请求路径映射到磁盘路径；返回 `Err(status)` 表示应当这么回应。
///
/// # Errors
///
/// 路径含穿越/非法组件或拼接结果越出服务根目录时返回 400。
pub fn resolve(root: &Path, raw_path: &str) -> Result<PathBuf, u16> {
    let path_only = raw_path.split(['?', '#']).next().unwrap_or("/");
    let decoded = percent_decode(path_only);
    let relative = decoded.trim_start_matches('/');
    let relative_path = safe_relative_path(relative, false).map_err(|_| 400u16)?;
    let mut target = root.join(&relative_path);
    // 只允许普通组件；helper 已保证，这里再断言拼接结果仍位于 root 内。
    if !target.starts_with(root) {
        return Err(400);
    }
    // 目录路径（含空路径＝站点根）一律解析到它的 index.html。
    if relative.is_empty() || relative.ends_with('/') || target.is_dir() {
        target.push("index.html");
    }
    Ok(target)
}

/// 把候选文件解析为真实路径并确认仍在 `root` 内；不存在或越界返回 `None`。
///
/// `resolve` 的字面校验之外的第二道防线：符号链接或平台路径解析差异不能把
/// `fs::read` 带出服务根目录。
fn contained_existing_file(root: &Path, target: &Path) -> Option<PathBuf> {
    let root = std::fs::canonicalize(root).ok()?;
    let target = std::fs::canonicalize(target).ok()?;
    if target.starts_with(&root) && target.is_file() {
        Some(target)
    } else {
        None
    }
}

/// 处理一个请求。
fn handle(root: &Path, state: &Arc<ServerState>, request: Request) {
    state.requests.fetch_add(1, Ordering::Relaxed);
    let url = request.url().to_string();
    let path_key = url.split(['?', '#']).next().unwrap_or("/").to_string();
    if let Ok(mut guard) = state.received.lock() {
        let entry = guard.entry(path_key).or_insert(0);
        *entry = entry.saturating_add(1);
    }
    if request.method() != &Method::Get && request.method() != &Method::Head {
        let _ = request.respond(Response::empty(StatusCode(405)));
        return;
    }
    let target = match resolve(root, &url) {
        Ok(target) => target,
        Err(status) => {
            let _ = request.respond(Response::empty(StatusCode(status)));
            return;
        }
    };
    let Some(target) = contained_existing_file(root, &target) else {
        let _ = request.respond(Response::empty(StatusCode(404)));
        return;
    };
    let Ok(bytes) = std::fs::read(&target) else {
        let _ = request.respond(Response::empty(StatusCode(404)));
        return;
    };
    let (content_type, is_fallback) = mime::content_type(&target.to_string_lossy());
    if is_fallback && let Ok(mut guard) = state.mime_fallbacks.lock() {
        let path = url.split(['?', '#']).next().unwrap_or("/").to_string();
        if !guard.contains(&path) {
            guard.push(path);
        }
    }

    let total = bytes.len();
    let range = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Range"))
        .and_then(|header| parse_range(header.value.as_str(), total));

    let mut headers = Vec::with_capacity(4);
    for (name, value) in [
        ("Content-Type", content_type),
        ("Cache-Control", "no-store"),
        ("Accept-Ranges", "bytes"),
    ] {
        let Some(item) = header(name, value) else {
            let _ = request.respond(Response::empty(StatusCode(500)));
            return;
        };
        headers.push(item);
    }
    let response = if let Some((start, end)) = range {
        let Some(slice) = bytes.get(start..=end).map(<[u8]>::to_vec) else {
            let _ = request.respond(Response::empty(StatusCode(416)));
            return;
        };
        let Some(content_range) = header("Content-Range", &format!("bytes {start}-{end}/{total}"))
        else {
            let _ = request.respond(Response::empty(StatusCode(500)));
            return;
        };
        headers.push(content_range);
        let length = slice.len();
        Response::new(
            StatusCode(206),
            headers,
            Cursor::new(slice),
            Some(length),
            None,
        )
    } else {
        let length = bytes.len();
        Response::new(
            StatusCode(200),
            headers,
            Cursor::new(bytes),
            Some(length),
            None,
        )
    };
    if request.respond(response).is_err() {
        state.respond_errors.fetch_add(1, Ordering::Relaxed);
    }
}

/// 构造响应头（名称/值非法时返回 `None`）。
fn header(name: &str, value: &str) -> Option<Header> {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).ok()
}

/// 解析 `Range: bytes=a-b`，返回闭区间与是否命中的标记。
///
/// 不支持的形态（多段、后缀式）一律当作"没有 Range"返回整份——给整份永远正确，
/// 给错的分段才会制造假失败。
#[must_use]
pub fn parse_range(value: &str, total: usize) -> Option<(usize, usize)> {
    let rest = value.trim().strip_prefix("bytes=")?;
    if rest.contains(',') {
        return None;
    }
    let (start, end) = rest.split_once('-')?;
    let start: usize = start.trim().parse().ok()?;
    if total == 0 || start >= total {
        return None;
    }
    let last = total.saturating_sub(1);
    let end = if end.trim().is_empty() {
        last
    } else {
        end.trim().parse::<usize>().ok()?.min(last)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    #[test]
    fn percent_decode_handles_basic_escapes() {
        assert_eq!(percent_decode("/a%20b"), "/a b");
        assert_eq!(percent_decode("/%2e%2e/etc"), "/../etc");
        assert_eq!(percent_decode("/plain"), "/plain");
        assert_eq!(percent_decode("/bad%zz"), "/bad%zz");
    }

    #[test]
    fn traversal_is_rejected() {
        let root = Path::new("/srv/public");
        assert_eq!(resolve(root, "/../etc/passwd"), Err(400));
        assert_eq!(resolve(root, "/%2e%2e/etc/passwd"), Err(400));
        assert_eq!(resolve(root, "/a/../../b"), Err(400));
        assert!(resolve(root, "/a/b.css").is_ok());
    }

    #[test]
    fn windows_shaped_paths_are_rejected() {
        let root = Path::new("/srv/public");
        // `C:foo` 在 Windows 上是 `Component::Prefix`（驱动器相对路径）且没有
        // RootDir；旧检查只拒绝 ParentDir/RootDir 会放行。其他 Windows 形态
        // （反斜杠、编码斜杠、盘符、控制字符）也必须跨平台拒绝，不能只在
        // Windows 主机才由 `Path::components()` 拦截。
        for bad in [
            "/C:foo",
            "/C:/foo",
            "/C%3afoo",
            "/C:/Windows/win.ini",
            r"C:\Windows\win.ini",
            r"\Windows\win.ini",
            r"\\server\share\x",
            "/..%5c..%5coutside.html",
            "/%5cWindows%5cwin.ini",
            "/a%5c..%5c..%5coutside.txt",
            "/a%00b.css",
            "/a%0ab.css",
            "/a%7fb.css",
        ] {
            assert_eq!(resolve(root, bad), Err(400), "{bad:?} 必须拒绝");
        }
        assert_eq!(resolve(root, r"/a\..\..\b"), Err(400));
    }

    #[test]
    fn directory_paths_map_to_index() {
        let root = Path::new("/srv/public");
        assert_eq!(
            resolve(root, "/").expect("ok"),
            Path::new("/srv/public/index.html")
        );
        assert_eq!(
            resolve(root, "/demo/").expect("ok"),
            Path::new("/srv/public/demo/index.html")
        );
        assert_eq!(
            resolve(root, "/demo/?h=abc#frag").expect("ok"),
            Path::new("/srv/public/demo/index.html")
        );
        assert_eq!(
            resolve(root, "/nope.js?h=abc").expect("ok"),
            Path::new("/srv/public/nope.js")
        );
    }

    #[test]
    fn existing_directory_without_trailing_slash_maps_to_index() {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or_default(|delta| delta.as_nanos());
        let dir = std::env::temp_dir().join(format!(
            "sepctl-server-index-{}-{stamp}",
            std::process::id()
        ));
        std::fs::create_dir_all(dir.join("demo")).expect("建目录");
        assert_eq!(
            resolve(&dir, "/demo").expect("目录路径"),
            dir.join("demo").join("index.html")
        );
        assert_eq!(
            resolve(&dir, "/demo/").expect("尾斜杠目录"),
            dir.join("demo").join("index.html")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn range_parsing() {
        assert_eq!(parse_range("bytes=0-99", 1000), Some((0, 99)));
        assert_eq!(parse_range("bytes=500-", 1000), Some((500, 999)));
        assert_eq!(parse_range("bytes=0-9999", 1000), Some((0, 999)));
        assert_eq!(
            parse_range("bytes=0-99,200-299", 1000),
            None,
            "多段不支持，回整份"
        );
        assert_eq!(parse_range("bytes=1000-", 1000), None);
        assert_eq!(parse_range("items=0-1", 1000), None);
        assert_eq!(parse_range("bytes=99-1", 1000), None);
    }

    #[test]
    fn concurrent_gets_all_succeed() {
        // 回归背景：壳仓 quality.yml 的 /a/abduction/ 在 2 vCPU runner 上首波 6 个
        // target 冷启动时出现 15–19 个在途未响应请求（含阻塞 CSS），文档停在
        // readyState=interactive。并发压测要守住「服务器在所有请求上都必须回 200」，
        // 否则任何并发调优都只是在掩盖服务器一侧的丢请求。
        let dir = scratch_dir("concurrent");
        std::fs::create_dir_all(dir.join("css")).expect("建目录");
        let body: Vec<u8> = vec![b'x'; 64 * 1024];
        std::fs::write(dir.join("css/big.css"), &body).expect("写大 css");
        std::fs::write(dir.join("css/small.css"), b"a{}").expect("写小 css");
        std::fs::write(dir.join("index.html"), b"<html></html>").expect("写 html");

        let server = StaticServer::start(&dir, 0).expect("启动服务器");
        let base = server.base_url();
        let port = server.address.port();

        // 24 个线程 × 3 个资源 = 72 个并发 GET，覆盖「同一批资源被多 target 同时拉取」。
        let mut handles = Vec::new();
        for index in 0..24 {
            handles.push(std::thread::spawn(move || {
                let resources = ["css/big.css", "css/small.css", "index.html"];
                let resource = resources[index % resources.len()];
                let status = raw_get_status(port, &format!("/{resource}"), None)
                    .unwrap_or_else(|error| panic!("第 {index} 个并发 GET 失败：{error}"));
                (resource, status)
            }));
        }
        let mut failed = Vec::new();
        for handle in handles {
            let (resource, status) = handle.join().expect("并发线程不应 panic");
            if status != 200 {
                failed.push((resource, status));
            }
        }
        assert!(
            failed.is_empty(),
            "并发 GET 必须全部 200；失败：{failed:?}（base {base}）"
        );
        assert_eq!(
            server.respond_errors(),
            0,
            "写响应不应出现任何错误（respond_errors 必须为 0）"
        );
        let received = server.received();
        assert_eq!(
            received.get("/css/big.css"),
            Some(&8),
            "8 次大文件请求必须都到达服务器"
        );
        assert_eq!(
            received.get("/css/small.css"),
            Some(&8),
            "8 次小文件请求必须都到达服务器"
        );
        assert_eq!(
            received.get("/index.html"),
            Some(&8),
            "8 次页面请求必须都到达服务器"
        );

        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn stalled_reader_does_not_block_other_requests() {
        // 头阻（head-of-line blocking）回归：tiny_http 的响应写在 `recv_timeout`
        // 的调用线程里，对端不读响应体时 write 会阻塞。旧实现 8 个 worker 全部被
        // 慢客户端占满后，别的连接上的请求会一直排队——正是「15–19 个在途未响应
        // 请求、文档停在 interactive」的可疑形态。响应必须与接收解耦：任何慢客户端
        // 只能拖住它自己那一个请求。
        let dir = scratch_dir("stalled");
        let big: Vec<u8> = vec![b'y'; 4 * 1024 * 1024];
        std::fs::write(dir.join("big.css"), &big).expect("写大文件");
        std::fs::write(dir.join("small.css"), b"a{}").expect("写小文件");

        let server = StaticServer::start(&dir, 0).expect("启动服务器");
        let port = server.address.port();

        // 8 个「只读头、不读体」的连接把旧的 8 个 worker 全部钉住。
        let mut stalled = Vec::new();
        for _ in 0..8 {
            let mut stream = std::net::TcpStream::connect(("127.0.0.1", port)).expect("连接");
            std::net::TcpStream::set_read_timeout(&stream, Some(std::time::Duration::from_secs(5)))
                .expect("设读超时");
            write_get(&mut stream, "/big.css", None).expect("发大文件请求");
            // 读到响应头即停：body 留在内核缓冲区里，把服务器的写端堵住。
            let _ = read_headers(&mut stream).expect("读响应头");
            stalled.push(stream);
        }
        // 给服务器一点时间进入「写大文件被阻塞」的状态。
        std::thread::sleep(std::time::Duration::from_millis(300));

        // 此时再发 16 个正常请求：它们必须在 10 s 内全部 200。
        let mut handles = Vec::new();
        for index in 0..16 {
            handles.push(std::thread::spawn(move || {
                raw_get_status(port, "/small.css", None)
                    .unwrap_or_else(|error| panic!("第 {index} 个正常 GET 失败：{error}"))
            }));
        }
        let started = std::time::Instant::now();
        let statuses: Vec<u16> = handles
            .into_iter()
            .map(|handle| handle.join().expect("正常 GET 线程不应 panic"))
            .collect();
        assert_eq!(
            statuses,
            vec![200u16; 16],
            "慢客户端不得阻塞其它请求（耗时 {:?}）",
            started.elapsed()
        );
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "其它请求被头阻拖延超过 10 s"
        );

        // 放掉慢客户端，让服务器把被阻塞的写收尾（连接重置属于正常关闭）。
        drop(stalled);
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert_eq!(
            server.respond_errors(),
            0,
            "客户端主动断开（ConnectionReset）不计写失败"
        );

        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn server_serves_range_and_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-server-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(dir.join("css")).expect("建目录");
        std::fs::write(dir.join("css/tokens.css"), b"0123456789").expect("写 css");
        std::fs::write(dir.join("index.html"), b"<html></html>").expect("写 html");

        let server = StaticServer::start(&dir, 0).expect("启动服务器");
        let base = server.base_url();
        assert!(base.starts_with("http://127.0.0.1:"));

        let body = ureq_get(&format!("{base}css/tokens.css"));
        assert_eq!(body.0, 200);
        assert_eq!(body.1, "text/css; charset=utf-8");
        assert_eq!(body.2, "0123456789");

        let ranged = ureq_get_with(&format!("{base}css/tokens.css"), &[("Range", "bytes=0-3")]);
        assert_eq!(ranged.0, 206);
        assert_eq!(ranged.2, "0123");

        let missing = ureq_get(&format!("{base}nope.js"));
        assert_eq!(missing.0, 404);

        drop(server);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 建一个带唯一后缀的临时目录（测试并行时不互相踩）。
    fn scratch_dir(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-server-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    /// 用裸 `TcpStream` 发一个 HTTP/1.1 GET，返回状态码（只读响应头）。
    fn raw_get_status(
        port: u16,
        path: &str,
        headers: Option<&[(&str, &str)]>,
    ) -> std::io::Result<u16> {
        let mut stream = std::net::TcpStream::connect(("127.0.0.1", port))?;
        stream.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(std::time::Duration::from_secs(30)))?;
        write_get(&mut stream, path, headers)?;
        let (status, _) = read_headers(&mut stream)?;
        Ok(status)
    }

    /// 写一条 `Connection: close` 的 GET。
    fn write_get(
        stream: &mut std::net::TcpStream,
        path: &str,
        headers: Option<&[(&str, &str)]>,
    ) -> std::io::Result<()> {
        use std::io::Write;
        let mut request =
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n");
        if let Some(headers) = headers {
            for (name, value) in headers {
                let _ = write!(request, "{name}: {value}\r\n");
            }
        }
        request.push_str("\r\n");
        stream.write_all(request.as_bytes())
    }

    /// 读到响应头结束（`\r\n\r\n`），返回状态码与其余已读字节。**不读取响应体**：
    /// 慢读客户端测试要靠「不读体」把服务器的写端堵住。
    fn read_headers(stream: &mut std::net::TcpStream) -> std::io::Result<(u16, Vec<u8>)> {
        use std::io::Read;
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            if let Some(position) = buffer.windows(4).position(|window| window == b"\r\n\r\n") {
                let status = buffer[..position]
                    .split(|byte| *byte == b'\n')
                    .next()
                    .and_then(|line| line.split(|byte| *byte == b' ').nth(1))
                    .and_then(|code| std::str::from_utf8(code).ok())
                    .and_then(|code| code.trim().parse::<u16>().ok())
                    .unwrap_or(0);
                return Ok((status, buffer));
            }
            let read = stream.read(&mut chunk)?;
            if read == 0 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "连接在响应头之前关闭",
                ));
            }
            buffer.extend_from_slice(&chunk[..read]);
            if buffer.len() > 256 * 1024 {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "响应头异常过长",
                ));
            }
        }
    }

    /// 借助 `tiny_http` 自己的客户端发一个 GET。
    fn ureq_get(url: &str) -> (u16, String, String) {
        ureq_get_with(url, &[])
    }

    /// 带额外头的 GET。
    fn ureq_get_with(url: &str, headers: &[(&str, &str)]) -> (u16, String, String) {
        use std::io::Read;
        let parsed = url.trim_start_matches("http://");
        let (authority, path) = parsed.split_once('/').expect("URL 必含路径");
        let mut stream = std::net::TcpStream::connect(authority).expect("连服务器");
        let mut request =
            format!("GET /{path} HTTP/1.1\r\nHost: {authority}\r\nConnection: close\r\n");
        for (name, value) in headers {
            let _ = write!(request, "{name}: {value}\r\n");
        }
        request.push_str("\r\n");
        std::io::Write::write_all(&mut stream, request.as_bytes()).expect("发请求");
        let mut response = Vec::new();
        stream.read_to_end(&mut response).expect("读响应");
        let text = String::from_utf8_lossy(&response).into_owned();
        let (head, body) = text.split_once("\r\n\r\n").unwrap_or((&text, ""));
        let status = head
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .unwrap_or(0);
        let content_type = head
            .lines()
            .find(|line| line.to_ascii_lowercase().starts_with("content-type:"))
            .map_or_default(|line| line["content-type:".len()..].trim().to_string());
        (status, content_type, body.to_string())
    }
}
