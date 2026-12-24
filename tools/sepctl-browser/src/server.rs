//! 本地静态服务器（ARCH §4.2）。
//!
//! 用 `tiny_http` 而不是 `axum`：依赖树 3 个 vs 50+，同步阻塞模型放一个
//! `std::thread` 就够，也不会和 chromiumoxide 的事件循环争同一个 tokio runtime 的 worker。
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
    workers: Vec<std::thread::JoinHandle<()>>,
}

impl StaticServer {
    /// 在 `127.0.0.1:port` 上启动，服务 `root`。
    ///
    /// 端口被占用时**直接报错**而不自动换端口：`--build` 会把 base_url 写成
    /// `http://127.0.0.1:<port>/`，端口一变产物里的绝对 URL 就全错了（ARCH §4.7）。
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
        let mut workers = Vec::new();
        // tiny_http 内部按连接派发接收任务，但 `request.respond` 的响应写入发生在调用
        // `recv_timeout` 的线程里——单 worker 时任何一次对端暂不读取的写入都会让整个
        // 服务器队头阻塞。给接收循环 8 个 worker 作为并发加固（默认并发 6 页 × 每页
        // ≤6 连接）；空闲 worker 在 100 ms 轮询里只做一次原子读。
        for _ in 0..8 {
            let server = Arc::clone(&server);
            let state = Arc::clone(&state);
            let root = root.clone();
            workers.push(std::thread::spawn(move || loop {
                if state.stop.load(Ordering::Relaxed) {
                    break;
                }
                match server.recv_timeout(std::time::Duration::from_millis(100)) {
                    Ok(Some(request)) => handle(&root, &state, request),
                    Ok(None) => continue,
                    Err(_) => break,
                }
            }));
        }
        Ok(Self {
            address: bound,
            state,
            root,
            server,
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
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    /// 按去查询串路径统计的已收请求数。
    #[must_use]
    pub fn received(&self) -> std::collections::BTreeMap<String, usize> {
        self.state
            .received
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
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
    }
}

/// URL 解码（只处理 `%XX`；不解码 `%2F` 的意义在于——解码后仍会走 `..` 检查，
/// 所以这里直译也不会放过穿越，只是别让 `%2e` 之类绕过字符串比较）。
#[must_use]
pub fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let high = (bytes[index + 1] as char).to_digit(16);
            let low = (bytes[index + 2] as char).to_digit(16);
            if let (Some(high), Some(low)) = (high, low) {
                out.push((high * 16 + low) as u8);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 把请求路径映射到磁盘路径；返回 `Err(status)` 表示应当这么回应。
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
        *guard.entry(path_key).or_insert(0) += 1;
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
    if is_fallback {
        if let Ok(mut guard) = state.mime_fallbacks.lock() {
            let path = url.split(['?', '#']).next().unwrap_or("/").to_string();
            if !guard.contains(&path) {
                guard.push(path);
            }
        }
    }

    let total = bytes.len();
    let range = request
        .headers()
        .iter()
        .find(|header| header.field.equiv("Range"))
        .and_then(|header| parse_range(header.value.as_str(), total));

    let mut headers = vec![
        header("Content-Type", content_type),
        header("Cache-Control", "no-store"),
        header("Accept-Ranges", "bytes"),
    ];
    let response = match range {
        Some((start, end)) => {
            let slice = bytes[start..=end].to_vec();
            headers.push(header(
                "Content-Range",
                &format!("bytes {start}-{end}/{total}"),
            ));
            let length = slice.len();
            Response::new(
                StatusCode(206),
                headers,
                Cursor::new(slice),
                Some(length),
                None,
            )
        }
        None => {
            let length = bytes.len();
            Response::new(
                StatusCode(200),
                headers,
                Cursor::new(bytes),
                Some(length),
                None,
            )
        }
    };
    if request.respond(response).is_err() {
        state.respond_errors.fetch_add(1, Ordering::Relaxed);
    }
}

/// 构造响应头。
fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("静态服务器响应头必须合法")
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
    let end = if end.trim().is_empty() {
        total - 1
    } else {
        end.trim().parse::<usize>().ok()?.min(total - 1)
    };
    if end < start {
        return None;
    }
    Some((start, end))
}

#[cfg(test)]
mod tests {
    use super::*;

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
            .map(|delta| delta.as_nanos())
            .unwrap_or_default();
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
    fn server_serves_range_and_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!(
            "sepctl-server-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|delta| delta.as_nanos())
                .unwrap_or_default()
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

    /// 借助 tiny_http 自己的客户端发一个 GET。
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
            request.push_str(&format!("{name}: {value}\r\n"));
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
            .map(|line| line["content-type:".len()..].trim().to_string())
            .unwrap_or_default();
        (status, content_type, body.to_string())
    }
}
