//! sepctl 浏览器子系统：静态服务器 + Chrome CDP + 事件采集 + 就绪判定。
//!
//! 本轮（T10/T11）交付"能真跑一页"的完整链路：起静态服务器 → 启动本机 Chrome →
//! 逐页订阅 `Runtime`/`Log`/`Network`/`Page` 事件 → 导航 → 三层就绪判定 → 判定失败项。
//!
//! 三条设计原则（都是踩过才知道的）：
//! 1. **不用 chromiumoxide 的 fetcher**：它走 GitHub Releases，本机与很多 CI 都不通。
//!    找不到浏览器就退出 3，交给人去装。
//! 2. **`--build` 必须用 `http://127.0.0.1:<port>/` 重建产物**：`get_url` 输出的是线上
//!    绝对 URL，直接服务现有 `public/` 会变成"本地 HTML + 线上资源"的混合测试。
//! 3. **`Log.enable` 是必需项**：CSP 违规只在 `Log` 域，`Runtime.consoleAPICalled` 看不到。
//!
//! 边界为什么是独立 crate 而不是 `#[cfg(feature)]`：见 ARCH §1.2 —— 依赖列表与
//! 测试面都干净得多，默认构建必然是零浏览器依赖。

pub mod axe;
pub mod collect;
pub mod dom;
pub mod launch;
pub mod layout;
pub mod matrix;
pub mod nojs;
pub mod perf;
pub mod ready;
pub mod server;

use collect::{
    finalize, in_scope, is_ignored, is_mime_suspect, ConsoleEntry, LogEntry, NetworkSamples,
    RawFailure, Verdict,
};
use matrix::{LoadTask, PageRoute, Theme, Viewport};

/// 运行期错误。
///
/// 区分两类不是为了好看：**启动失败是环境问题，不是页面不达标**。两者都报
/// exit 1 的话，CI 上 Chrome 起不来会被读成"主题有缺陷"，排查方向一开始就错。
/// 内部错误走 4（与 sepctl-core 的 EXIT_INTERNAL 对齐），判定失败走 1。
#[derive(Debug, Clone)]
pub enum RunError {
    /// 环境/内部问题（浏览器起不来、端口占用等）。
    Internal(String),
    /// 页面判定失败或前置条件不满足（产物缺失、筛选为空等）。
    Fail(String),
}

impl RunError {
    /// 对应的进程退出码。
    #[must_use]
    pub fn exit_code(&self) -> u8 {
        match self {
            Self::Internal(_) => 4,
            Self::Fail(_) => 1,
        }
    }

    /// 人类可读的消息。
    #[must_use]
    pub fn message(&self) -> &str {
        match self {
            Self::Internal(message) | Self::Fail(message) => message,
        }
    }
}

impl std::fmt::Display for RunError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.message())
    }
}

impl From<String> for RunError {
    fn from(message: String) -> Self {
        Self::Fail(message)
    }
}

impl From<&str> for RunError {
    fn from(message: &str) -> Self {
        Self::Fail(message.to_string())
    }
}
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::dom::{GetDocumentParams, GetOuterHtmlParams};
use chromiumoxide::cdp::browser_protocol::emulation::{
    MediaFeature, SetCpuThrottlingRateParams, SetDeviceMetricsOverrideParams,
    SetEmulatedMediaParams, SetScriptExecutionDisabledParams,
};
use chromiumoxide::cdp::browser_protocol::log::{EnableParams as LogEnable, EventEntryAdded};
use chromiumoxide::cdp::browser_protocol::network::{
    EnableParams as NetworkEnable, EventLoadingFailed, EventLoadingFinished,
    EventRequestWillBeSent, EventResponseReceived, OverrideNetworkStateParams,
    SetCacheDisabledParams,
};
use chromiumoxide::cdp::browser_protocol::page::{
    AddScriptToEvaluateOnNewDocumentParams, EnableParams as PageEnable,
    EventJavascriptDialogOpening,
};
use chromiumoxide::cdp::js_protocol::runtime::{
    EnableParams as RuntimeEnable, EventConsoleApiCalled, EventExceptionThrown,
};
use futures_util::StreamExt;

/// 一次运行的全部输入。
#[derive(Debug, Clone)]
pub struct BrowserOptions {
    /// 服务根（产物目录）。
    pub root: std::path::PathBuf,
    /// 监听端口。
    pub port: u16,
    /// Chrome 可执行文件。
    pub chrome_path: Option<std::path::PathBuf>,
    /// 只测匹配路由的页面。
    pub only: Option<String>,
    /// 视口集。
    pub viewports: Vec<Viewport>,
    /// 主题集。
    pub themes: Vec<Theme>,
    /// 失败阈值（`serious` / `critical` / `any`）。
    pub fail_on: String,
    /// axe 源码（`None` = 不跑 axe，例如 `--no-js`）。
    pub axe_source: Option<String>,
    /// axe 判定阈值。
    pub axe_threshold: axe::Threshold,
    /// allowlist 里登记的 axe 规则 id（命中即抑制，但计入 `axe_allowed`）。
    pub allow_rules: Vec<String>,
    /// 关掉脚本执行（`--no-js`），改做静态可读性断言。
    pub no_js: bool,
    /// 并发度（`--concurrency`，默认 6；CLI 上限 8）。
    pub concurrency: usize,
    /// 性能抽样页数（`--perf-sample`，默认 5；0 = 不采样）。
    pub perf_sample: usize,
    /// 主题走"跟随系统"通道：URL 不带 `?theme=`，由 `prefers-color-scheme` 决定。
    pub theme_follow: bool,
}

/// 一次加载的结果。
#[derive(Debug, Clone)]
pub struct LoadResult {
    /// 稳定 id（`<route> <viewport> <theme>`）。
    pub id: String,
    /// 路由。
    pub route: String,
    /// 视口。
    pub viewport: String,
    /// 主题。
    pub theme: String,
    /// 判定。
    pub verdict: Verdict,
    /// 请求数。
    pub requests: usize,
    /// 加载耗时（毫秒）。
    pub elapsed_ms: u64,
    /// 加载本身是否失败（导航报错等）。
    pub navigation_error: Option<String>,
    /// DOM 结构失败项。
    pub dom: Vec<dom::DomFailure>,
    /// axe 违规（已归一化）。
    pub axe: Vec<axe::Violation>,
    /// axe 是否真的跑起来了；`false` 时 `axe` 为空不代表没有违规。
    pub axe_ran: bool,
    /// 被 allowlist 抑制掉的 axe 违规条数（保留在报告里，防止"静默豁免"）。
    pub axe_allowed: usize,
    /// `--no-js` 的静态可读性失败项。
    pub nojs: Vec<nojs::NoJsFailure>,
    /// 横向溢出等布局失败项（来自 L3 的实测 scrollWidth）。
    pub layout: Vec<layout::LayoutFailure>,
    /// 页面实际的 `document.documentElement.dataset.theme`（JS 关掉时为 `None`）。
    pub theme_actual: Option<String>,
    /// 性能采样（仅 `task.perf` 的加载有值）。
    pub perf: Option<perf::PerfSample>,
}

/// 一次运行的报告。
#[derive(Debug, Clone)]
pub struct RunReport {
    /// 服务器 base_url。
    pub base_url: String,
    /// Chrome 版本。
    pub chrome_version: String,
    /// Chrome 路径。
    pub chrome_path: String,
    /// 命中兜底 MIME 的路径。
    pub mime_fallbacks: Vec<String>,
    /// 逐次加载结果（矩阵阶段，已按 id 稳定排序）。
    pub loads: Vec<LoadResult>,
    /// 性能采样结果（串行阶段，已按 id 稳定排序）。
    pub perf: Vec<LoadResult>,
    /// 失败阈值。
    pub fail_on: String,
    /// axe 判定阈值。
    pub axe_threshold: axe::Threshold,
}

impl RunReport {
    /// 失败次数。
    #[must_use]
    pub fn failed_loads(&self) -> usize {
        self.loads
            .iter()
            .filter(|load| self.load_failed(load))
            .count()
    }

    /// 单次加载是否失败（含 DOM 与 axe）。
    #[must_use]
    pub fn load_failed(&self, load: &LoadResult) -> bool {
        load.navigation_error.is_some()
            || load.verdict.failed()
            || !load.dom.is_empty()
            || !load.nojs.is_empty()
            || !load.layout.is_empty()
            || theme_mismatch(load)
            || axe::exceeds(&load.axe, self.axe_threshold)
    }

    /// 序列化为报告 JSON（ARCH §4.8 的字段子集）。
    #[must_use]
    pub fn to_json(&self) -> Value {
        let console_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.console_errors.len())
            .sum();
        let log_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.log_errors.len())
            .sum();
        let csp_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.csp_violations.len())
            .sum();
        let network_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.network_failures.len())
            .sum();
        json!({
            "schema": "sepctl-browser-report/1",
            "environment": {
                "chrome_version": self.chrome_version,
                "chrome_path": self.chrome_path,
                "base_url": self.base_url,
                "fail_on": self.fail_on,
            },
            "server": { "mime_fallbacks": self.mime_fallbacks },
            "summary": {
                "loads": self.loads.len(),
                "failed": self.failed_loads(),
                "console": console_total,
                "log_errors": log_total,
                "csp_violations": csp_total,
                "network_failed": network_total,
                "dom_failed": self.loads.iter().map(|load| load.dom.len()).sum::<usize>(),
                "nojs_failed": self.loads.iter().map(|load| load.nojs.len()).sum::<usize>(),
                "layout_failed": self.loads.iter().map(|load| load.layout.len()).sum::<usize>(),
                "theme_mismatch": self.loads.iter().filter(|load| theme_mismatch(load)).count(),
                "perf_samples": self.perf.len(),
                "perf_missing": self.perf.iter().filter(|load| load.perf.is_none()).count(),
                "axe_critical": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "critical").count(),
                "axe_serious": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "serious").count(),
                "axe_moderate": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "moderate").count(),
                "axe_minor": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "minor").count(),
            },
            "pages": self.loads.iter().map(|load| json!({
                "id": load.id,
                "route": load.route,
                "viewport": load.viewport,
                "theme": load.theme,
                "requests": load.requests,
                "elapsed_ms": load.elapsed_ms,
                "navigation_error": load.navigation_error,
                "console": load.verdict.console_errors.iter().map(|entry| json!({
                    "type": entry.kind, "text": entry.text, "url": entry.url, "line": entry.line,
                })).collect::<Vec<_>>(),
                "log_entries": load.verdict.log_errors.iter().chain(load.verdict.csp_violations.iter()).map(|entry| json!({
                    "source": entry.source, "level": entry.level, "text": entry.text, "url": entry.url,
                })).collect::<Vec<_>>(),
                "exceptions": load.verdict.exceptions,
                "network": { "failed": load.verdict.network_failures.iter().map(|failure| json!({
                    "url": failure.url, "error": failure.error_text, "rule": failure.rule,
                })).collect::<Vec<_>>() },
                "dom": load.dom.iter().map(dom::DomFailure::to_json).collect::<Vec<_>>(),
                "nojs": load.nojs.iter().map(|failure| json!({
                    "rule": failure.rule, "detail": failure.detail,
                })).collect::<Vec<_>>(),
                "layout": load.layout.iter().map(layout::LayoutFailure::to_json).collect::<Vec<_>>(),
                "axe": axe::to_json(&load.axe),
                "axe_ran": load.axe_ran,
                "axe_allowed": load.axe_allowed,
                "theme_actual": load.theme_actual,
                "failed": self.load_failed(load),
            })).collect::<Vec<_>>(),
            "perf_pages": self.perf.iter().map(|load| json!({
                "id": load.id,
                "route": load.route,
                "viewport": load.viewport,
                "theme": load.theme,
                "elapsed_ms": load.elapsed_ms,
                "navigation_error": load.navigation_error,
                "theme_actual": load.theme_actual,
                "perf": load.perf.as_ref().map(perf::to_json),
            })).collect::<Vec<_>>(),
        })
    }
}

/// 主题断言失败：页面 JS 报出来的 `dataset.theme` 与任务主题不一致。
///
/// 这条抓的正是"CSP 把 `theme-init.js` 拦了"那类缺陷——静态 HTML 的
/// `data-theme="light"` 会让人以为一切正常，但深色用户看到的仍是亮色。
/// JS 被关掉时 `theme_actual` 为 `None`，不做断言（那是 `--no-js` 的已知取舍）。
#[must_use]
pub fn theme_mismatch(load: &LoadResult) -> bool {
    load.theme_actual
        .as_deref()
        .is_some_and(|actual| actual != load.theme)
}

/// 跑一次浏览器测试。
///
/// 跑完整矩阵。并发由 `--concurrency` 控制（每个任务一个独立 Target 与独立
/// 累加器，因此不需要共享可变状态）；性能采样阶段强制串行，避免互相争 CPU
/// 把 LCP/TBT 测成噪声。
pub async fn run(options: &BrowserOptions) -> Result<RunReport, RunError> {
    let pages = matrix::enumerate(&options.root);
    if pages.is_empty() {
        return Err(RunError::Fail(format!(
            "{} 下没有任何 HTML 产物；先跑 zola build",
            options.root.display()
        )));
    }
    let tasks = matrix::expand(
        &pages,
        &options.viewports,
        &options.themes,
        options.only.as_deref(),
    );
    if tasks.is_empty() {
        return Err(RunError::Fail(format!(
            "--only {:?} 没有匹配任何页面",
            options.only.clone().unwrap_or_default()
        )));
    }

    let server =
        server::StaticServer::start(&options.root, options.port).map_err(RunError::Internal)?;
    let base_url = server.base_url();
    let allowed_hosts = vec![server.address.to_string()];

    let profile = profile_dir().map_err(RunError::Internal)?;
    let args = launch::launch_args(&profile);
    let resolved = launch::resolve(options.chrome_path.as_deref());
    let chrome = resolved
        .chrome
        .ok_or_else(|| "找不到 Chrome/Chromium；用 --chrome-path 或装一份".to_string())?;

    // 启动失败重试一次：CI 上 Chrome 偶发以 21 退出（QA 复现 3 次），
    // 这不是页面缺陷。重试仍失败按 Internal(4) 报，不让它冒充"主题不达标"。
    // 配置在循环内重建：BrowserConfig 不保证 Clone，重建比依赖实现细节稳。
    let mut launched = None;
    let mut last_error = String::new();
    for attempt in 0..2 {
        let config = BrowserConfig::builder()
            .chrome_executable(&chrome.path)
            .args(args.clone())
            // axe 注入（653 KB）会让首帧明显变慢；默认请求超时会把正常加载判成超时。
            // 性能采集还要额外等最长 5 s 的 CLS 稳定窗口，同样走这条超时。
            .request_timeout(std::time::Duration::from_secs(120))
            .launch_timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(|error| format!("Chrome 启动配置不合法：{error}"))?;
        match Browser::launch(config).await {
            Ok(pair) => {
                launched = Some(pair);
                break;
            }
            Err(error) => {
                last_error = format!("启动 Chrome 失败（第 {} 次）：{error}", attempt + 1);
                if attempt == 0 {
                    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                }
            }
        }
    }
    let (mut browser, mut handler) =
        launched.ok_or_else(|| RunError::Internal(last_error.clone()))?;
    let handler_task = tokio::spawn(async move { while handler.next().await.is_some() {} });

    let version = browser
        .version()
        .await
        .map(|value| value.product)
        .unwrap_or_else(|_| "unknown".to_string());

    // 矩阵阶段：并发跑，结果按任务下标落槽，最后按 id 稳定排序。
    // 事件隔离靠"每次加载一个独立 Target + 独立累加器"，不共享可变状态。
    let total = tasks.len();
    let slots: Arc<Mutex<Vec<Option<LoadResult>>>> =
        Arc::new(Mutex::new((0..total).map(|_| None).collect()));
    let cursor = Arc::new(AtomicUsize::new(0));
    let concurrency = options.concurrency.max(1).min(total);
    let mut workers = Vec::with_capacity(concurrency);
    for _ in 0..concurrency {
        let slots = Arc::clone(&slots);
        let cursor = Arc::clone(&cursor);
        // `async move` 需要把共享状态按值捕获；这里先把长生命周期的东西
        // shadow 成引用（引用本身是 Copy），避免把 Browser 整个搬进协程。
        let browser = &browser;
        let base_url = &base_url;
        let allowed_hosts = &allowed_hosts;
        let tasks = &tasks;
        workers.push(async move {
            loop {
                let index = cursor.fetch_add(1, Ordering::SeqCst);
                if index >= tasks.len() {
                    break;
                }
                let load = load_one(browser, base_url, allowed_hosts, &tasks[index], options).await;
                if let Ok(mut guard) = slots.lock() {
                    guard[index] = Some(load);
                }
            }
        });
    }
    futures_util::future::join_all(workers).await;
    let mut loads: Vec<LoadResult> = slots
        .lock()
        .map(|mut guard| guard.drain(..).flatten().collect())
        .unwrap_or_default();
    loads.sort_by(|left, right| left.id.cmp(&right.id));

    // 性能阶段：**必须串行**（ARCH §4.6）。并发会让同一台机器的 CPU 争抢
    // 直接反映成 TBT 虚高——那不是站点的性能，是测量方式的性能。
    // 性能抽样跟随 --only：带着过滤条件跑的时候，用户想看的是被过滤页的性能，
    // 而不是全站均匀抽 5 页。不带过滤时才是全站均匀抽样。
    let perf_pages: Vec<PageRoute> = match options.only.as_deref() {
        Some(filter) => pages
            .iter()
            .filter(|page| matrix::matches_only(&page.route, filter))
            .cloned()
            .collect(),
        None => pages.clone(),
    };
    let perf_tasks = matrix::perf_tasks(&perf_pages, options.perf_sample);
    let mut perf: Vec<LoadResult> = Vec::with_capacity(perf_tasks.len());
    for task in &perf_tasks {
        perf.push(load_one(&browser, &base_url, &allowed_hosts, task, options).await);
    }
    perf.sort_by(|left, right| left.id.cmp(&right.id));

    let _ = browser.close().await;
    handler_task.abort();
    let mime_fallbacks = server.mime_fallbacks();
    drop(server);
    let _ = std::fs::remove_dir_all(&profile);

    Ok(RunReport {
        base_url,
        chrome_version: version,
        chrome_path: chrome.path.display().to_string(),
        mime_fallbacks,
        loads,
        perf,
        fail_on: options.fail_on.clone(),
        axe_threshold: options.axe_threshold,
    })
}

/// 建一个临时 profile 目录（冷缓存语义要求无持久 profile）。
fn profile_dir() -> Result<std::path::PathBuf, String> {
    let dir = std::env::temp_dir().join(format!(
        "sepctl-chrome-profile-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|delta| delta.as_nanos())
            .unwrap_or_default()
    ));
    std::fs::create_dir_all(&dir).map_err(|error| format!("建 profile 目录失败：{error}"))?;
    Ok(dir)
}

/// 加载一页并采集。
async fn load_one(
    browser: &Browser,
    base_url: &str,
    allowed_hosts: &[String],
    task: &LoadTask,
    options: &BrowserOptions,
) -> LoadResult {
    let options_axe = options.axe_source.clone();
    let started = Instant::now();
    let mut result = LoadResult {
        id: task.id(),
        route: task.page.route.clone(),
        viewport: task.viewport.to_string(),
        theme: task.theme.as_str().to_string(),
        verdict: Verdict::default(),
        requests: 0,
        elapsed_ms: 0,
        navigation_error: None,
        dom: Vec::new(),
        axe: Vec::new(),
        axe_ran: false,
        axe_allowed: 0,
        nojs: Vec::new(),
        layout: Vec::new(),
        theme_actual: None,
        perf: None,
    };

    let page = match browser.new_page("about:blank").await {
        Ok(page) => page,
        Err(error) => {
            result.navigation_error = Some(format!("无法创建 Target：{error}"));
            result.elapsed_ms = millis(started);
            return result;
        }
    };

    // 视口必须在导航前设好：布局断言读的是导航后的首帧。
    // DPR 与 mobile 按 ARCH §4.7：375/390 → 3、768 → 2，三档都是 mobile（触摸语义）。
    let (device_scale_factor, mobile) = matrix::device_profile(task.viewport);
    if let Ok(metrics) = SetDeviceMetricsOverrideParams::builder()
        .width(i64::from(task.viewport.width))
        .height(i64::from(task.viewport.height))
        .device_scale_factor(device_scale_factor)
        .mobile(mobile)
        .build()
    {
        let _ = page.execute(metrics).await;
    }

    // 主题双路之一：`prefers-color-scheme`。主路径仍是 `?theme=`（theme-init.js
    // 先读查询参数），这里模拟的系统偏好只在"不带参数"时生效——`--theme-follow`
    // 正是用这条通道验证"跟随系统"，两路不互相覆盖（ARCH §4.7）。
    let media = SetEmulatedMediaParams::builder()
        .media("screen")
        .feature(MediaFeature::new(
            "prefers-color-scheme",
            task.theme.as_str(),
        ))
        .build();
    let _ = page.execute(media).await;

    // 性能采样的三件事：冷缓存、移动条件节流、观测器。都必须在导航前设好。
    let throttle = if task.perf {
        let _ = page.execute(SetCacheDisabledParams::new(true)).await;
        if task.viewport.width <= 768 {
            // Slow 4G：1.6 Mbps / 750 kbps / 150 ms + CPU 4×（ARCH §4.6）。
            let _ = page.execute(SetCpuThrottlingRateParams::new(4.0)).await;
            let _ = page
                // `Network.emulateNetworkConditions` 已被 CDP 标记 deprecated，
                // 官方推荐 `overrideNetworkState`，语义相同（离线/延迟/上下行吞吐）。
                .execute(OverrideNetworkStateParams::new(
                    false,
                    150.0,
                    1.6 * 1024.0 * 1024.0 / 8.0,
                    750.0 * 1024.0 / 8.0,
                ))
                .await;
            "slow4g+cpu4x"
        } else {
            "none"
        }
    } else {
        "none"
    };
    if task.perf {
        if let Ok(params) = AddScriptToEvaluateOnNewDocumentParams::builder()
            .source(perf::observer_script())
            .build()
        {
            let _ = page.execute(params).await;
        }
    }

    // `--no-js`：在导航前关掉脚本执行。注意这也会禁掉 `Runtime.evaluate`，
    // 所以后续取 HTML 必须走 `DOM.getOuterHTML`（DOM 域不受脚本开关影响）。
    if options.no_js {
        let params = SetScriptExecutionDisabledParams::new(true);
        {
            let _ = page.execute(params).await;
        }
    }

    // axe 必须在**文档解析前**注册：导航后再 evaluate 会漏掉初始 DOM，
    // 且导航会清掉之前注入的全局。
    if let Some(source) = &options_axe {
        // 用 CDP 结构体而不是高层封装（ARCH §4.5 明确要求）：0.9.1 的高层封装
        // 会把脚本当"表达式"在**当前页**求值，而不是注册成"每次新文档前执行"。
        if let Ok(params) = AddScriptToEvaluateOnNewDocumentParams::builder()
            .source(axe::inject_script(source))
            .build()
        {
            let _ = page.execute(params).await;
        }
    }

    // 域必须先 enable 再导航；事件订阅同理。
    let _ = page.execute(RuntimeEnable::default()).await;
    let _ = page.execute(LogEnable::default()).await;
    let _ = page.execute(NetworkEnable::default()).await;
    let _ = page.execute(PageEnable::default()).await;

    let console: Arc<Mutex<Vec<ConsoleEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let logs: Arc<Mutex<Vec<LogEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let exceptions: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let dialogs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let samples: Arc<Mutex<NetworkSamples>> = Arc::new(Mutex::new(NetworkSamples::default()));
    let outstanding = Arc::new(AtomicI64::new(0));
    let mut joined = Vec::new();

    if let Ok(mut stream) = page.event_listener::<EventConsoleApiCalled>().await {
        let sink = Arc::clone(&console);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                let text = event
                    .args
                    .iter()
                    .map(|argument| {
                        argument.value.as_ref().map_or_else(
                            || argument.description.clone().unwrap_or_default(),
                            ToString::to_string,
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(" ");
                let frame = event
                    .stack_trace
                    .as_ref()
                    .and_then(|trace| trace.call_frames.first());
                let url = frame.map(|frame| frame.url.clone()).unwrap_or_default();
                let line = frame.map_or(0, |frame| u32::try_from(frame.line_number).unwrap_or(0));
                if let Ok(mut guard) = sink.lock() {
                    guard.push(ConsoleEntry {
                        kind: format!("{:?}", event.r#type).to_lowercase(),
                        text,
                        url,
                        line,
                    });
                }
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventEntryAdded>().await {
        let sink = Arc::clone(&logs);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                if let Ok(mut guard) = sink.lock() {
                    guard.push(LogEntry {
                        source: format!("{:?}", event.entry.source).to_lowercase(),
                        level: format!("{:?}", event.entry.level).to_lowercase(),
                        text: event.entry.text.clone(),
                        url: event.entry.url.clone().unwrap_or_default(),
                    });
                }
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventExceptionThrown>().await {
        let sink = Arc::clone(&exceptions);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                if let Ok(mut guard) = sink.lock() {
                    guard.push(event.exception_details.text.clone());
                }
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventJavascriptDialogOpening>().await {
        let sink = Arc::clone(&dialogs);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                if let Ok(mut guard) = sink.lock() {
                    guard.push(format!("{:?}", event.r#type));
                }
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventRequestWillBeSent>().await {
        let sink = Arc::clone(&samples);
        let counter = Arc::clone(&outstanding);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                counter.fetch_add(1, Ordering::Relaxed);
                if let Ok(mut guard) = sink.lock() {
                    guard.requested.push(event.request.url.clone());
                }
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventResponseReceived>().await {
        let sink = Arc::clone(&samples);
        let counter = Arc::clone(&outstanding);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                let status = u32::try_from(event.response.status).unwrap_or(0);
                let url = event.response.url.clone();
                let mime_type = event.response.mime_type.clone();
                let suspect = is_mime_suspect(&url, &mime_type);
                if let Ok(mut guard) = sink.lock() {
                    if status < 400 {
                        guard.succeeded.insert(url.clone());
                    } else {
                        guard.bad_status.push((url.clone(), status));
                    }
                    if suspect {
                        guard.mime_suspect.push(url);
                    }
                }
                counter.fetch_sub(1, Ordering::Relaxed);
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventLoadingFailed>().await {
        let sink = Arc::clone(&samples);
        let counter = Arc::clone(&outstanding);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                let blocked = event
                    .blocked_reason
                    .as_ref()
                    .map(|reason| format!("{reason:?}"))
                    .unwrap_or_default();
                let failure = RawFailure {
                    // `loadingFailed` 只带 requestId；URL 由 `requestWillBeSent` 侧维护，
                    // 这里用 blockedReason 兜底，两遍规则只看 error_text 与 succeeded 集合。
                    url: blocked.clone(),
                    error_text: event.error_text.clone(),
                    blocked_reason: blocked,
                    resource_type: format!("{:?}", event.r#type),
                };
                if let Ok(mut guard) = sink.lock() {
                    guard.failures.push(failure);
                }
                counter.fetch_sub(1, Ordering::Relaxed);
            }
        }));
    }

    if let Ok(mut stream) = page.event_listener::<EventLoadingFinished>().await {
        let counter = Arc::clone(&outstanding);
        joined.push(tokio::spawn(async move {
            while stream.next().await.is_some() {
                counter.fetch_sub(1, Ordering::Relaxed);
            }
        }));
    }

    let suffix = if options.theme_follow {
        String::new()
    } else {
        format!("?theme={}", task.theme.as_str())
    };
    let url = if task.page.route == "/" {
        format!("{base_url}{suffix}")
    } else {
        format!(
            "{base_url}{}{suffix}",
            task.page.route.trim_start_matches('/')
        )
    };

    // 不用 CDP 的 Page.navigate（`page.goto` 同理）：chromiumoxide 把它的
    // 响应与「页面 load 生命周期」绑在一起，且等待上限**硬编码** 30 s
    // （FrameNavigationRequest::new 的默认 timeout，不受 BrowserConfig 的
    // request_timeout 影响）。MathJax 页在十几页并发下 `load` 可能晚于 30 s，
    // 正常加载会被误判成 "Request timed out"（实测 56 次加载里 8 次，全是
    // math 两页；Page.navigate 与 goto 一样中招）。
    // 改用 about:blank 上的一行 JS 改 location.href：导航不经过 CDP 的
    // navigation watcher，没有 30 s 上限；就绪判定完全交给我们的 L2/L3。
    // 副作用：导航层错误（连接被拒等）不再有专门的错误消息，而是表现为
    // 网络失败项（loadingFailed 且从未成功），判定结果一致。
    let jump = format!(
        "window.location.href = {}",
        serde_json::to_string(&url).unwrap_or_else(|_| format!("'{url}'"))
    );
    let navigated = match page.evaluate(jump).await {
        Ok(_) => true,
        Err(error) => {
            result.navigation_error = Some(format!("导航失败 {url}：{error}"));
            false
        }
    };
    if navigated {
        // L2 的前置条件：先等到**至少一个请求在途**（≤5 s），否则导航提交后
        // 请求尚未发出时会立刻观察到"空闲窗口"，L2 空转通过。
        let _ = wait_first_request(&Arc::clone(&outstanding), 5_000).await;
        let _ = wait_network_idle(
            &Arc::clone(&outstanding),
            ready::L2_IDLE_MS,
            ready::L2_TIMEOUT_MS,
        )
        .await;
        // no-js 模式下 `Runtime.evaluate` 会**永久挂起**（实测：脚本执行被禁后
        // Chrome 不返回也不报错），所以 L3 的语义等待必须跳过：
        // 静态 HTML 没有字体/MathJax/Pagefind 需要等。
        if !options.no_js {
            // L3 的返回值不只是"等到没等到"，它还带着末帧后的布局度量；
            // 丢返回值等于把横向溢出的唯一证据扔掉（DoD #10）。
            if let Ok(evaluation) = page.evaluate(ready::wait_script()).await {
                if let Some(value) = evaluation.value() {
                    if let Some(metrics) = layout::from_l3(value) {
                        result.layout = layout::assertions(metrics);
                    }
                }
            }
        }
    }

    // 主题断言：`theme-init.js` 若被 CSP 拦掉，静态 HTML 的 data-theme 仍是
    // 模板里的 "light"，但这里读到的会是 light——正是要抓的缺陷。
    if !options.no_js && result.navigation_error.is_none() {
        if let Ok(evaluation) = page
            .evaluate("document.documentElement.dataset.theme || ''")
            .await
        {
            if let Ok(actual) = evaluation.into_value::<String>() {
                if !actual.is_empty() {
                    result.theme_actual = Some(actual);
                }
            }
        }
    }

    // 性能采集：观测器已在文档解析前注入，这里读回并等 CLS 稳定窗口。
    // 采样页不跑 axe：653 KB 的注入本身会污染 TBT/LCP。
    if task.perf && !options.no_js && result.navigation_error.is_none() {
        if let Ok(evaluation) = page.evaluate(perf::collect_script()).await {
            if let Some(value) = evaluation.value() {
                result.perf = perf::parse(value, throttle);
            }
        }
    }

    // axe：导航与就绪判定都完成后跑（它要的是稳定后的 DOM）。
    if options_axe.is_some() && !options.no_js && !task.perf && result.navigation_error.is_none() {
        if let Ok(evaluation) = page.evaluate(axe::run_script()).await {
            if let Some(value) = evaluation.value() {
                if value["ok"].as_bool().unwrap_or(false) {
                    result.axe_ran = true;
                    if let Some(items) = value["violations"].as_array() {
                        let all = axe::normalize(items);
                        // allowlist 只按规则 id 抑制；被抑制的条数照样记进报告，
                        // 否则"豁免"会变成看不见的静默通过。
                        let (allowed, kept): (Vec<_>, Vec<_>) = all
                            .into_iter()
                            .partition(|item| options.allow_rules.contains(&item.rule));
                        result.axe_allowed = allowed.iter().map(|item| item.occurrences).sum();
                        result.axe = kept;
                    }
                } else {
                    result.navigation_error = Some(format!(
                        "axe 未能运行：{}",
                        value["reason"].as_str().unwrap_or("unknown")
                    ));
                }
            }
        }
    }

    // 取导航后的 HTML：一律走 `DOM.getOuterHTML`（no-js 下 `evaluate` 已被禁掉，
    // 而 DOM 域不受脚本开关影响——这条也是 no-js 能成立的前提）。
    if result.navigation_error.is_none() {
        if let Some(html) = outer_html(&page).await {
            let base = url::Url::parse(base_url)
                .unwrap_or_else(|_| url::Url::parse("http://127.0.0.1/").expect("兜底 base"));
            result.dom = dom::check_html(&task.page.artifact, &html, &base);
            if options.no_js {
                result.nojs = nojs::assertions(&html);
            }
        } else {
            result.navigation_error =
                Some("无法取得页面 HTML（DOM.getOuterHTML 失败）".to_string());
        }
    }

    // 给事件任务一点时间把最后几条消息送进累加器。
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    for handle in joined {
        handle.abort();
    }
    let _ = page.close().await;

    if let Ok(guard) = console.lock() {
        result.verdict.console_errors = guard
            .iter()
            .filter(|entry| matches!(entry.kind.as_str(), "error" | "warning" | "assert"))
            .cloned()
            .collect();
    }
    if let Ok(guard) = logs.lock() {
        for entry in guard.iter() {
            let is_csp =
                entry.source == "security" && entry.text.contains("Content Security Policy");
            if is_csp {
                result.verdict.csp_violations.push(entry.clone());
            } else if entry.level == "error" && !is_ignored(&entry.url) {
                // 404 会同时出现在 Log 域与 Network 域；两处都按同一张忽略表处理，
                // 否则"只忽略一半"会让同一个失败从另一个通道漏过来。
                result.verdict.log_errors.push(entry.clone());
            }
        }
    }
    if let Ok(guard) = samples.lock() {
        result.requests = guard.requested.len();
        // CSP 优先：其它失败可能只是它的后果（ARCH §4.3 的优先级要求）。
        if result.verdict.csp_violations.is_empty() {
            result.verdict.network_failures = finalize(&guard)
                .into_iter()
                .filter(|failure| !is_ignored(&failure.url))
                .filter(|failure| {
                    in_scope(&failure.url, allowed_hosts) || failure.rule == "mime_suspect"
                })
                .collect();
        }
    }
    if let Ok(guard) = exceptions.lock() {
        result.verdict.exceptions = guard.clone();
    }
    if let Ok(guard) = dialogs.lock() {
        result.verdict.dialogs = guard.clone();
    }
    result.elapsed_ms = millis(started);
    result
}

/// 轮询"在途请求数"，观察 500 ms 空闲窗口。
/// 等到第一个在途请求出现（导航提交与首个请求发出之间有窗口）。
async fn wait_first_request(counter: &Arc<AtomicI64>, timeout_ms: u64) -> bool {
    let started = Instant::now();
    loop {
        if counter.load(Ordering::Relaxed) > 0 {
            return true;
        }
        if started.elapsed().as_millis() >= u128::from(timeout_ms) {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

async fn wait_network_idle(counter: &Arc<AtomicI64>, idle_ms: u64, timeout_ms: u64) -> bool {
    let started = Instant::now();
    let mut quiet_since: Option<Instant> = None;
    loop {
        let outstanding = counter.load(Ordering::Relaxed);
        if outstanding <= 0 {
            let since = quiet_since.get_or_insert_with(Instant::now);
            if since.elapsed().as_millis() >= u128::from(idle_ms) {
                return true;
            }
        } else {
            quiet_since = None;
        }
        if started.elapsed().as_millis() >= u128::from(timeout_ms) {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

/// 毫秒数。
fn millis(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// 页面枚举的便捷出口。
#[must_use]
pub fn pages_of(root: &Path) -> Vec<PageRoute> {
    matrix::enumerate(root)
}

/// 报告里用到的全部失败 URL（便于测试断言）。
#[must_use]
pub fn failed_urls(report: &RunReport) -> BTreeSet<String> {
    report
        .loads
        .iter()
        .flat_map(|load| {
            load.verdict
                .network_failures
                .iter()
                .map(|failure| failure.url.clone())
                .collect::<Vec<_>>()
        })
        .collect()
}

/// 用 DOM 域取整份 HTML（不依赖 `Runtime.evaluate`，因此 `--no-js` 下也能用）。
async fn outer_html(page: &chromiumoxide::page::Page) -> Option<String> {
    let params = GetDocumentParams::builder().depth(-1).build();
    let document = page.execute(params).await.ok()?;
    let params = GetOuterHtmlParams::builder()
        .node_id(document.result.root.node_id)
        .build();
    let html = page.execute(params).await.ok()?;
    Some(html.result.outer_html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_json_has_the_required_fields() {
        let report = RunReport {
            base_url: "http://127.0.0.1:8899/".to_string(),
            chrome_version: "HeadlessChrome/158".to_string(),
            chrome_path: "C:/chrome.exe".to_string(),
            mime_fallbacks: vec!["/weird".to_string()],
            loads: vec![LoadResult {
                id: "/ 375x667 light".to_string(),
                route: "/".to_string(),
                viewport: "375x667".to_string(),
                theme: "light".to_string(),
                verdict: Verdict::default(),
                requests: 12,
                elapsed_ms: 300,
                navigation_error: None,
                dom: Vec::new(),
                axe: Vec::new(),
                axe_ran: true,
                axe_allowed: 0,
                nojs: Vec::new(),
                layout: Vec::new(),
                theme_actual: None,
                perf: None,
            }],
            fail_on: "serious".to_string(),
            axe_threshold: axe::Threshold::default(),
            perf: Vec::new(),
        };
        let json = report.to_json();
        assert_eq!(
            json["environment"]["chrome_version"],
            json!("HeadlessChrome/158")
        );
        assert_eq!(json["summary"]["loads"], json!(1));
        assert_eq!(json["summary"]["failed"], json!(0));
        assert_eq!(json["server"]["mime_fallbacks"][0], json!("/weird"));
        assert!(json["pages"][0]["console"].is_array());
        assert!(json["pages"][0]["log_entries"].is_array());
        assert!(json["pages"][0]["network"]["failed"].is_array());
    }

    #[test]
    fn report_counts_failures() {
        let mut verdict = Verdict::default();
        verdict.exceptions.push("boom".to_string());
        let report = RunReport {
            base_url: String::new(),
            chrome_version: String::new(),
            chrome_path: String::new(),
            mime_fallbacks: Vec::new(),
            loads: vec![LoadResult {
                id: "x".to_string(),
                route: "/".to_string(),
                viewport: "1x1".to_string(),
                theme: "light".to_string(),
                verdict,
                requests: 0,
                elapsed_ms: 1,
                navigation_error: None,
                dom: Vec::new(),
                axe: Vec::new(),
                axe_ran: true,
                axe_allowed: 0,
                nojs: Vec::new(),
                layout: Vec::new(),
                theme_actual: None,
                perf: None,
            }],
            fail_on: "serious".to_string(),
            axe_threshold: axe::Threshold::default(),
            perf: Vec::new(),
        };
        assert_eq!(report.failed_loads(), 1);
        assert!(failed_urls(&report).is_empty());
    }
}
