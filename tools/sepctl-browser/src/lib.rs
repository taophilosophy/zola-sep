#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        reason = "测试代码允许直接算术运算，便于构造断言数据"
    )
)]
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
pub mod contrast;
pub mod dom;
pub mod flame;
pub mod launch;
pub mod layout;
pub mod matrix;
pub mod nojs;
pub mod perf;
pub mod ready;
pub mod server;
pub mod visual;
pub mod visualrun;

use collect::{
    ConsoleEntry, LogEntry, NetworkSamples, RawFailure, Verdict, finalize, in_scope, is_ignored,
    is_mime_suspect,
};
use matrix::{LoadTask, PageRoute, Theme, Viewport};

/// 运行期错误。
///
/// 区分两类不是为了好看：**启动失败是环境问题，不是页面不达标**。两者都报
/// exit 1 的话，CI 上 Chrome 起不来会被读成"主题有缺陷"，排查方向一开始就错。
/// 内部错误走 4（与 sepctl-core 的 `EXIT_INTERNAL` 对齐），判定失败走 1。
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
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::audits::{EnableParams as AuditsEnable, EventIssueAdded};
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
use chromiumoxide::cdp::js_protocol::profiler::{
    EnableParams as ProfilerEnable, SetSamplingIntervalParams, StartParams as ProfilerStart,
    StopParams as ProfilerStop,
};
use chromiumoxide::cdp::js_protocol::runtime::{
    EnableParams as RuntimeEnable, EventConsoleApiCalled, EventExceptionThrown,
};
use futures_util::StreamExt;
use futures_util::stream::PollNext;

/// 把 `u64` 按 IEEE-754 最近舍入转成 `f64`（不触发 `cast_precision_loss`）。
pub(crate) fn u64_as_f64(value: u64) -> f64 {
    serde_json::Number::from(value).as_f64().unwrap_or_default()
}

/// 把 `i64` 按 IEEE-754 最近舍入转成 `f64`（不触发 `cast_precision_loss`）。
pub(crate) fn i64_as_f64(value: i64) -> f64 {
    serde_json::Number::from(value).as_f64().unwrap_or_default()
}

/// 把 `usize` 转成 `f64`（不触发 `cast_precision_loss`）。
pub(crate) fn usize_as_f64(value: usize) -> f64 {
    u64_as_f64(u64::try_from(value).unwrap_or(u64::MAX))
}

/// 把 `f64` 四舍五入并饱和到 `0..=255`（替代可能截断/丢失符号的裸 `as u8`）。
pub(crate) fn f64_to_u8_round(value: f64) -> u8 {
    let clamped = value.round().clamp(0.0, 255.0);
    format!("{clamped:.0}").parse::<u8>().unwrap_or(0)
}

/// 把 `f64` 按向零截断并饱和到 `usize` 范围（替代裸 `as usize`）。
pub(crate) fn f64_to_usize(value: f64) -> usize {
    if !value.is_finite() || value < 0.0 {
        return 0;
    }
    format!("{:.0}", value.trunc())
        .parse::<usize>()
        .unwrap_or(usize::MAX)
}

/// 线上目标输入（`--target online`）。
#[derive(Debug, Clone)]
pub struct OnlineTarget {
    /// 规范化后的站点 `base_url（以` `/` 结尾）。
    pub base_url: String,
    /// 页面清单（`matrix::parse_urls` 解析结果）。
    pub pages: Vec<PageRoute>,
}

/// 一次运行的全部输入。
#[allow(
    clippy::struct_excessive_bools,
    reason = "CLI 开关按原样映射为独立布尔字段，拆子结构会改变公共 API 形状"
)]
#[derive(Debug, Clone)]
pub struct BrowserOptions {
    /// 服务根（产物目录；线上模式忽略）。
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
    /// 线上目标；`Some` 时不起本地静态服务器，直接访问实际部署站点。
    pub online: Option<OnlineTarget>,
    /// 只跑性能采样阶段（跳过页面矩阵）。
    pub profile_only: bool,
    /// 火焰图输出目录；设置后为性能采样页采集 CDP CPU Profile。
    pub flame_dir: Option<std::path::PathBuf>,
    /// 跳过整页 HTML 外传与 DOM 审计（线上全量扫描省去大页面的抓取/解析成本）。
    pub no_dom: bool,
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
    /// 布局未判定的原因：文档未在 L3 窗口内到达 `readyState=complete` 时，
    /// 量到的 `scrollWidth` 只是中间态，按「跳过」登记而不是判成站点缺陷。
    pub layout_skipped: Option<String>,
    /// 交互态对比度失败项（顶栏语言按钮悬停：真实鼠标移动触发 `:hover` 后读计算样式）。
    pub contrast: Vec<contrast::ContrastFailure>,
    /// 页面实际的 `document.documentElement.dataset.theme`（JS 关掉时为 `None`）。
    pub theme_actual: Option<String>,
    /// 就绪判定结束时 `document.readyState`（排查加载卡在何处）。
    pub ready_state: Option<String>,
    /// 结束审计时仍未见响应的同源请求 URL（排查 L2/L3 超时用；正常为空）。
    pub pending: Vec<String>,
    /// 环境挂起分类（`pending` 非空且其它计数全 0 时才有值）。
    ///
    /// 只用于让报告一眼分清「环境挂起」与「页面缺陷」，**不放宽判定**：
    /// 带 `stall` 的加载照样算失败（见 `RunReport::load_failed`）。
    pub stall: Option<ready::Stall>,
    /// 性能采样（仅 `task.perf` 的加载有值）。
    pub perf: Option<perf::PerfSample>,
    /// 主文档 HTTP 状态码（`Network.responseReceived` 的 Document 响应）。
    pub document_status: Option<u16>,
    /// CDP CPU Profile 原始 JSON（仅 `--flame-dir` 下的性能采样加载有值）。
    pub cpu_profile: Option<Value>,
    /// 火焰图采集错误（仅 `--flame-dir` 时）。
    pub flame_error: Option<String>,
}

/// 一次运行的报告。
#[derive(Debug, Clone)]
pub struct RunReport {
    /// 运行模式（`local` / `online`）。
    pub mode: String,
    /// 目标 `base_url`。
    pub base_url: String,
    /// Chrome 版本。
    pub chrome_version: String,
    /// Chrome 路径。
    pub chrome_path: String,
    /// 命中兜底 MIME 的路径。
    pub mime_fallbacks: Vec<String>,
    /// 静态服务器收到的请求（按去查询串的路径计数；线上模式为空）。
    pub server_received: BTreeMap<String, usize>,
    /// 静态服务器 `respond` 写响应失败次数。
    pub server_respond_errors: usize,
    /// 逐次加载结果（矩阵阶段，已按 id 稳定排序）。
    pub loads: Vec<LoadResult>,
    /// 性能采样结果（串行阶段，已按 id 稳定排序）。
    pub perf: Vec<LoadResult>,
    /// 失败阈值。
    pub fail_on: String,
    /// axe 判定阈值。
    pub axe_threshold: axe::Threshold,
    /// 火焰图汇总（`--flame-dir` 时）。
    pub flame: Option<flame::FlameSummary>,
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
    ///
    /// **不改判定口径**：新增的 `stall` 分类不进入失败条件——它在
    /// `LoadResult::stall` 里只为诊断服务；这里仍然只看真实缺陷计数。
    #[must_use]
    pub fn load_failed(&self, load: &LoadResult) -> bool {
        load.navigation_error.is_some()
            || load.verdict.failed()
            || !load.dom.is_empty()
            || !load.nojs.is_empty()
            || !load.layout.is_empty()
            || !load.contrast.is_empty()
            || theme_mismatch(load)
            || axe::exceeds(&load.axe, self.axe_threshold)
    }

    /// 性能采样失败次数（导航失败、采样缺失或火焰图采集失败）。
    #[must_use]
    pub fn failed_perf(&self) -> usize {
        self.perf
            .iter()
            .filter(|load| self.perf_failed(load))
            .count()
    }

    /// 单次性能采样是否失败。
    #[must_use]
    pub fn perf_failed(&self, load: &LoadResult) -> bool {
        load.navigation_error.is_some() || load.flame_error.is_some() || load.perf.is_none()
    }

    /// 序列化为报告 JSON（ARCH §4.8 的字段子集）。
    #[allow(
        clippy::too_many_lines,
        reason = "报告 JSON 字段映射需保持单一结构，拆分函数会割裂字段对应关系"
    )]
    #[must_use]
    pub fn to_json(&self) -> Value {
        let console_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.console_errors.len())
            .sum();
        let console_all_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.console_all.len())
            .sum();
        let console_warning_total: usize = self
            .loads
            .iter()
            .flat_map(|load| load.verdict.console_all.iter())
            .filter(|entry| entry.kind == "warning")
            .count();
        let log_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.log_errors.len())
            .sum();
        let log_all_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.log_all.len())
            .sum();
        let log_warning_total: usize = self
            .loads
            .iter()
            .flat_map(|load| load.verdict.log_all.iter())
            .filter(|entry| entry.level == "warning")
            .count();
        let issue_total: usize = self
            .loads
            .iter()
            .map(|load| load.verdict.issues.len())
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
                "mode": self.mode,
                "chrome_version": self.chrome_version,
                "chrome_path": self.chrome_path,
                "base_url": self.base_url,
                "fail_on": self.fail_on,
            },
            "server": {
                "mime_fallbacks": self.mime_fallbacks,
                "respond_errors": self.server_respond_errors,
                "received": self.server_received,
            },
            "summary": {
                "loads": self.loads.len(),
                "failed": self.failed_loads(),
                "console": console_total,
                "console_all": console_all_total,
                "console_warnings": console_warning_total,
                "log_errors": log_total,
                "log_all": log_all_total,
                "log_warnings": log_warning_total,
                "issues": issue_total,
                "csp_violations": csp_total,
                "network_failed": network_total,
                "dom_failed": self.loads.iter().map(|load| load.dom.len()).sum::<usize>(),
                "nojs_failed": self.loads.iter().map(|load| load.nojs.len()).sum::<usize>(),
                "layout_failed": self.loads.iter().map(|load| load.layout.len()).sum::<usize>(),
                "layout_skipped": self.loads.iter().filter(|load| load.layout_skipped.is_some()).count(),
                "contrast_failed": self.loads.iter().map(|load| load.contrast.len()).sum::<usize>(),
                "theme_mismatch": self.loads.iter().filter(|load| theme_mismatch(load)).count(),
                "perf_samples": self.perf.len(),
                "perf_missing": self.perf.iter().filter(|load| load.perf.is_none()).count(),
                "perf_failed": self.failed_perf(),
                "axe_critical": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "critical").count(),
                "axe_serious": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "serious").count(),
                "axe_moderate": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "moderate").count(),
                "axe_minor": self.loads.iter().flat_map(|load| load.axe.iter()).filter(|v| v.impact == "minor").count(),
                "flame_runs": self.flame.as_ref().map_or(0, |summary| summary.runs.len()),
            },
            "pages": self.loads.iter().map(|load| json!({
                "id": load.id,
                "route": load.route,
                "viewport": load.viewport,
                "theme": load.theme,
                "status": load.document_status,
                "requests": load.requests,
                "elapsed_ms": load.elapsed_ms,
                "navigation_error": load.navigation_error,
                "console": load.verdict.console_errors.iter().map(|entry| json!({
                    "type": entry.kind, "text": entry.text, "url": entry.url, "line": entry.line,
                })).collect::<Vec<_>>(),
                "console_all": load.verdict.console_all.iter().map(|entry| json!({
                    "type": entry.kind, "text": entry.text, "url": entry.url, "line": entry.line,
                })).collect::<Vec<_>>(),
                "log_entries": load.verdict.log_errors.iter().chain(load.verdict.csp_violations.iter()).map(|entry| json!({
                    "source": entry.source, "level": entry.level, "text": entry.text, "url": entry.url,
                })).collect::<Vec<_>>(),
                "log_all": load.verdict.log_all.iter().map(|entry| json!({
                    "source": entry.source, "level": entry.level, "text": entry.text, "url": entry.url,
                })).collect::<Vec<_>>(),
                "issues": load.verdict.issues,
                "exceptions": load.verdict.exceptions,
                "network": { "failed": load.verdict.network_failures.iter().map(|failure| json!({
                    "url": failure.url, "error": failure.error_text, "rule": failure.rule,
                })).collect::<Vec<_>>() },
                "dom": load.dom.iter().map(dom::DomFailure::to_json).collect::<Vec<_>>(),
                "nojs": load.nojs.iter().map(|failure| json!({
                    "rule": failure.rule, "detail": failure.detail,
                })).collect::<Vec<_>>(),
                "layout": load.layout.iter().map(layout::LayoutFailure::to_json).collect::<Vec<_>>(),
                "layout_skipped": load.layout_skipped,
                "contrast": load.contrast.iter().map(contrast::ContrastFailure::to_json).collect::<Vec<_>>(),
                "axe": axe::to_json(&load.axe),
                "axe_ran": load.axe_ran,
                "axe_allowed": load.axe_allowed,
                "theme_actual": load.theme_actual,
                "ready_state": load.ready_state,
                "pending": load.pending,
                "failed": self.load_failed(load),
            })).collect::<Vec<_>>(),
            "perf_pages": self.perf.iter().map(|load| json!({
                "id": load.id,
                "route": load.route,
                "viewport": load.viewport,
                "theme": load.theme,
                "status": load.document_status,
                "elapsed_ms": load.elapsed_ms,
                "navigation_error": load.navigation_error,
                "flame_error": load.flame_error,
                "theme_actual": load.theme_actual,
                "perf": load.perf.as_ref().map(perf::to_json),
            })).collect::<Vec<_>>(),
            "flame": self.flame.as_ref().map(flame::FlameSummary::to_json),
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

/// 网络事件合并流里的统一事件类型。
enum NetEvent {
    /// 请求将发出。
    Request(Arc<EventRequestWillBeSent>),
    /// 收到响应。
    Response(Arc<EventResponseReceived>),
    /// 请求失败。
    Failed(Arc<EventLoadingFailed>),
    /// 请求完成。
    Finished(Arc<EventLoadingFinished>),
}

/// 合并流偏置策略：优先左侧事件（保持 request → response → failed → finished 顺序）。
fn prefer_left(_: &mut ()) -> PollNext {
    PollNext::Left
}

/// 跑一次浏览器测试。
///
/// 跑完整矩阵。并发由 `--concurrency` 控制（每个任务一个独立 Target 与独立
/// 累加器，因此不需要共享可变状态）；性能采样阶段强制串行，避免互相争 CPU
/// 把 LCP/TBT 测成噪声。
///
/// # Errors
///
/// 线上页面清单为空、本地产物缺失、筛选后无任务、找不到 Chrome、浏览器启动失败、
/// 火焰图写出失败，或 `--profile-only` 下性能采样无任务时返回 [`RunError`]。
#[allow(
    clippy::too_many_lines,
    reason = "浏览器运行主流程按阶段顺序编排，拆分需在函数间传递大量生命周期与状态"
)]
pub async fn run(options: &BrowserOptions) -> Result<RunReport, RunError> {
    let (pages, base_url, allowed_hosts, server) = if let Some(online) = &options.online {
        if online.pages.is_empty() {
            return Err(RunError::Fail(
                "线上目标没有任何页面（检查 --urls-file）".to_string(),
            ));
        }
        let base_url = matrix::normalize_base_url(&online.base_url)?;
        let host = matrix::authority_of(&base_url)?;
        (online.pages.clone(), base_url, vec![host], None)
    } else {
        let pages = matrix::enumerate(&options.root);
        if pages.is_empty() {
            return Err(RunError::Fail(format!(
                "{} 下没有任何 HTML 产物；先跑 zola build",
                options.root.display()
            )));
        }
        let server =
            server::StaticServer::start(&options.root, options.port).map_err(RunError::Internal)?;
        let base_url = server.base_url();
        let allowed_hosts = vec![server.address.to_string()];
        (pages, base_url, allowed_hosts, Some(server))
    };
    let tasks = if options.profile_only {
        Vec::new()
    } else {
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
        tasks
    };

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
    for attempt in 0..2usize {
        let config = BrowserConfig::builder()
            .chrome_executable(&chrome.path)
            // 显式指定独立 profile，避免 chromiumoxide 的默认共享
            // chromiumoxide-runner 目录被尚未退出的前一个 Chrome 锁住（ProcessSingleton）。
            .user_data_dir(&profile)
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
                last_error = format!(
                    "启动 Chrome 失败（第 {} 次）：{error}",
                    attempt.saturating_add(1)
                );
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
        .map_or_else(|_| "unknown".to_string(), |value| value.product);

    // 冷启动预热：Chrome 刚启动时，矩阵首批 Target 会停在 `readyState=loading`、
    // 唯一在途请求即首屏同步脚本 `js/theme-init.js`（带 SRI；历史 CI 多次复现，
    // 2026-12-25 部署 quality_gate 又在 2-vCPU runner 上出现：前 9 个串行加载全卡
    // 在 loading/theme-init.js，后 3 个才通过）。
    //
    // 旧实现 `browser.new_page(base_url)` 后立刻 `close()`——new_page 只创建 Target
    // 不等待导航，等于在首页请求刚发出时就把页面关掉，既没有预热网络/渲染进程，
    // 还留下一条被中止的 SRI 获取。现在显式导航并等到 `document.readyState ===
    // "complete"` 且 `theme-init.js` 已执行（`sepSyncHighlight` 为函数）再关闭；
    // 失败重试一次（两次共最多 ~180 s：单次 75 s 等待 + 15 s 余量）。预热失败不改变主流程：
    // 真实页面缺陷仍由矩阵断言暴露，诊断信息保持原口径。
    if options.online.is_none() && !tasks.is_empty() {
        for attempt in 0..2 {
            let warm = tokio::time::timeout(std::time::Duration::from_secs(90), async {
                let Ok(page) = browser.new_page("about:blank").await else {
                    return false;
                };
                let jump = format!(
                    "window.location.href = {}",
                    serde_json::to_string(&base_url).unwrap_or_else(|_| format!("'{base_url}'"))
                );
                let _ = page.evaluate(jump).await;
                let warm_started = Instant::now();
                let warm_timeout = std::time::Duration::from_secs(75);
                let mut ready = false;
                while warm_started.elapsed() < warm_timeout {
                    if let Ok(evaluation) = page
                        .evaluate("[document.readyState, typeof window.sepSyncHighlight].join('|')")
                        .await
                        && evaluation.value().and_then(Value::as_str) == Some("complete|function")
                    {
                        ready = true;
                        break;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
                let _ = page.close().await;
                ready
            })
            .await;
            if matches!(warm, Ok(true)) {
                break;
            }
            if attempt == 0 {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
            }
        }
    }

    // 矩阵阶段：并发跑，结果按任务下标落槽，最后按 id 稳定排序。
    // 事件隔离靠"每次加载一个独立 Target + 独立累加器"，不共享可变状态。
    //
    // **同页变体串行、跨页并行**（本地与线上同一口径，2026-12-25 起）：
    // Chrome 的 socket pool 是**按 profile 共享**的，对同主机（`127.0.0.1:<port>`）
    // 只有约 6 个并发连接。旧实现让同一路由的 12 个「视口 × 主题」变体同时开 target，
    // 540 个请求挤在 6 条连接上——后开的 target 的**阻塞渲染 CSS**排在先开 target 的
    // 54 个字体子集后面，文档停在 `readyState=interactive`，壳仓 quality 在 2 vCPU
    // runner 上因此 12 次加载里 6 次假红（run 51584789380）。按路由分组后：
    //   * 跨页并行度仍由 `--concurrency` 控制（全量矩阵同时开 6 个不同页面，总时长不变）；
    //   * 同一页的多变体共享同一时刻只有 1 个 target，没有同 URL 的自竞争；
    //   * `--only <路由>` 退化为串行——那正是 CI 的两条命令，串行换来可复现。
    // 线上模式同样分组：顺带让同 URL 的 HTML 命中 `max-age=600` 的缓存。
    let total = tasks.len();
    let groups: Vec<Vec<usize>> = {
        let mut groups: Vec<Vec<usize>> = Vec::new();
        let mut index = 0usize;
        while index < tasks.len() {
            let Some(first) = tasks.get(index) else {
                break;
            };
            let route = &first.page.route;
            let mut group = Vec::new();
            while let Some(task) = tasks.get(index) {
                if &task.page.route != route {
                    break;
                }
                group.push(index);
                index = index.saturating_add(1);
            }
            groups.push(group);
        }
        groups
    };
    let slots: Arc<Mutex<Vec<Option<LoadResult>>>> =
        Arc::new(Mutex::new((0..total).map(|_| None).collect()));
    let cursor = Arc::new(AtomicUsize::new(0));
    let concurrency = options.concurrency.max(1).min(groups.len());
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
        let groups = &groups;
        workers.push(async move {
            loop {
                let group_index = cursor.fetch_add(1, Ordering::SeqCst);
                if group_index >= groups.len() {
                    break;
                }
                let Some(group) = groups.get(group_index) else {
                    break;
                };
                for task_index in group {
                    let Some(task) = tasks.get(*task_index) else {
                        continue;
                    };
                    let load = load_one(browser, base_url, allowed_hosts, task, options).await;
                    if let Ok(mut guard) = slots.lock()
                        && let Some(slot) = guard.get_mut(*task_index)
                    {
                        *slot = Some(load);
                    }
                }
            }
        });
    }
    futures_util::future::join_all(workers).await;
    let mut loads: Vec<LoadResult> = slots
        .lock()
        .map_or_default(|mut guard| guard.drain(..).flatten().collect());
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
    if options.profile_only && perf_tasks.is_empty() {
        return Err(RunError::Fail(format!(
            "性能采样没有任何任务（--perf-sample {}，--only {:?}）",
            options.perf_sample,
            options.only.clone().unwrap_or_default()
        )));
    }
    let mut perf: Vec<LoadResult> = Vec::with_capacity(perf_tasks.len());
    for task in &perf_tasks {
        perf.push(load_one(&browser, &base_url, &allowed_hosts, task, options).await);
    }
    perf.sort_by(|left, right| left.id.cmp(&right.id));

    let flame_summary = if let Some(dir) = &options.flame_dir {
        let inputs: Vec<flame::FlameInput> = perf
            .iter()
            .filter_map(|load| {
                load.cpu_profile.clone().map(|profile| flame::FlameInput {
                    id: load.id.clone(),
                    route: load.route.clone(),
                    viewport: load.viewport.clone(),
                    theme: load.theme.clone(),
                    throttle: load
                        .perf
                        .as_ref()
                        .map_or_default(|sample| sample.throttle.clone()),
                    elapsed_ms: load.elapsed_ms,
                    profile,
                })
            })
            .collect();
        Some(flame::write_bundle(dir, &inputs).map_err(RunError::Fail)?)
    } else {
        None
    };

    let _ = browser.close().await;
    handler_task.abort();
    let mime_fallbacks = server
        .as_ref()
        .map_or_default(server::StaticServer::mime_fallbacks);
    let server_received = server
        .as_ref()
        .map_or_default(server::StaticServer::received);
    let server_respond_errors = server
        .as_ref()
        .map_or(0, server::StaticServer::respond_errors);
    drop(server);
    let _ = tokio::fs::remove_dir_all(&profile).await;

    Ok(RunReport {
        mode: if options.online.is_some() {
            "online".to_string()
        } else {
            "local".to_string()
        },
        base_url,
        chrome_version: version,
        chrome_path: chrome.path.display().to_string(),
        mime_fallbacks,
        server_received,
        server_respond_errors,
        loads,
        perf,
        fail_on: options.fail_on.clone(),
        axe_threshold: options.axe_threshold,
        flame: flame_summary,
    })
}

/// 建一个临时 profile 目录（冷缓存语义要求无持久 profile）。
pub(crate) fn profile_dir() -> Result<std::path::PathBuf, String> {
    let dir = std::env::temp_dir().join(format!(
        "sepctl-chrome-profile-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or_default(|delta| delta.as_nanos())
    ));
    std::fs::create_dir_all(&dir).map_err(|error| format!("建 profile 目录失败：{error}"))?;
    Ok(dir)
}

/// 加载一页并采集。
#[allow(
    clippy::too_many_lines,
    reason = "单页采集按 CDP 阶段顺序执行（导航/就绪/axe/对比度/DOM/汇总），拆分需传递大量跨阶段状态"
)]
async fn load_one(
    browser: &Browser,
    base_url: &str,
    allowed_hosts: &[String],
    task: &LoadTask,
    options: &BrowserOptions,
) -> LoadResult {
    let options_axe = options.axe_source.clone();
    let flame_enabled = task.perf && options.flame_dir.is_some();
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
        layout_skipped: None,
        contrast: Vec::new(),
        theme_actual: None,
        ready_state: None,
        pending: Vec::new(),
        stall: None,
        perf: None,
        document_status: None,
        cpu_profile: None,
        flame_error: None,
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
    if task.perf
        && let Ok(params) = AddScriptToEvaluateOnNewDocumentParams::builder()
            .source(perf::observer_script())
            .build()
    {
        let _ = page.execute(params).await;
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
    // DevTools Issues（Cookies、混合内容、弃用等）只在 Audits 域上报；
    // 它们和控制台告警一起构成"收干净提示"的采集面。
    let _ = page.execute(AuditsEnable::default()).await;

    let console: Arc<Mutex<Vec<ConsoleEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let logs: Arc<Mutex<Vec<LogEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let issues: Arc<Mutex<Vec<Value>>> = Arc::new(Mutex::new(Vec::new()));
    let exceptions: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let dialogs: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let samples: Arc<Mutex<NetworkSamples>> = Arc::new(Mutex::new(NetworkSamples::default()));
    let request_meta: Arc<Mutex<BTreeMap<String, (String, String)>>> =
        Arc::new(Mutex::new(BTreeMap::new()));
    let in_flight: Arc<Mutex<BTreeSet<String>>> = Arc::new(Mutex::new(BTreeSet::new()));
    let document_status: Arc<Mutex<Option<u16>>> = Arc::new(Mutex::new(None));
    let outstanding = Arc::new(AtomicI64::new(0));
    let requests_seen = Arc::new(AtomicUsize::new(0));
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
                let url = frame.map_or_default(|frame| frame.url.clone());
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

    if let Ok(mut stream) = page.event_listener::<EventIssueAdded>().await {
        let sink = Arc::clone(&issues);
        joined.push(tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                let value = serde_json::to_value(&event.issue).unwrap_or(Value::Null);
                // 本工具从 about:blank 用 location.href 跳转，Chrome 会把这次起始
                // 导航记成 NavigationEntryMarkedSkippable；它是测量方式的产物，
                // 不是站点问题，不计入 issues。
                let generic_details = value
                    .get("details")
                    .and_then(|details| details.get("genericIssueDetails"));
                let setup_artifact = value.get("code").and_then(Value::as_str)
                    == Some("GenericIssue")
                    && generic_details
                        .and_then(|details| details.get("errorType"))
                        .and_then(Value::as_str)
                        == Some("NavigationEntryMarkedSkippable")
                    && generic_details
                        .and_then(|details| details.get("request"))
                        .and_then(|request| request.get("url"))
                        .and_then(Value::as_str)
                        == Some("about:blank");
                if !setup_artifact && let Ok(mut guard) = sink.lock() {
                    guard.push(value);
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

    // 网络事件必须在**同一个任务**里按到达顺序处理：在途计数、requestId→URL 映射
    // 都依赖 RequestWillBeSent 先于 LoadingFailed/LoadingFinished。四个独立订阅任务
    // 会被调度乱序；即便放在同一个任务里，`select!` 在多个事件类型同时就绪时仍会
    // 随机挑分支（旧实现实测导致 responseReceived 先于 requestWillBeSent 被处理，
    // 留下永不回收的在途条目、白等 10 s L2 超时）。改用一个合并流：按嵌套顺序
    // request → response → failed → finished 轮询，且各通道内部保序，CDP 的到达
    // 顺序因此被完整保留。
    match (
        page.event_listener::<EventRequestWillBeSent>().await,
        page.event_listener::<EventResponseReceived>().await,
        page.event_listener::<EventLoadingFailed>().await,
        page.event_listener::<EventLoadingFinished>().await,
    ) {
        (Ok(request_stream), Ok(response_stream), Ok(failed_stream), Ok(finished_stream)) => {
            let sink = Arc::clone(&samples);
            let meta = Arc::clone(&request_meta);
            let flight = Arc::clone(&in_flight);
            let counter = Arc::clone(&outstanding);
            let seen = Arc::clone(&requests_seen);
            let doc_status = Arc::clone(&document_status);
            let mut merged = futures_util::stream::select_with_strategy(
                request_stream.map(NetEvent::Request),
                futures_util::stream::select_with_strategy(
                    response_stream.map(NetEvent::Response),
                    futures_util::stream::select_with_strategy(
                        failed_stream.map(NetEvent::Failed),
                        finished_stream.map(NetEvent::Finished),
                        prefer_left,
                    ),
                    prefer_left,
                ),
                prefer_left,
            );
            joined.push(tokio::spawn(async move {
                while let Some(event) = merged.next().await {
                    match event {
                        NetEvent::Request(event) => {
                            let key = format!("{:?}", event.request_id);
                            let url = event.request.url.clone();
                            let resource_type = format!("{:?}", event.r#type);
                            if let Ok(mut guard) = meta.lock() {
                                guard.insert(key.clone(), (url.clone(), resource_type));
                            }
                            let is_new_flight =
                                flight.lock().is_ok_and(|mut guard| guard.insert(key));
                            if is_new_flight {
                                counter.fetch_add(1, Ordering::Relaxed);
                            }
                            seen.fetch_add(1, Ordering::Relaxed);
                            if let Ok(mut guard) = sink.lock() {
                                guard.requested.push(url);
                            }
                        }
                        NetEvent::Response(event) => {
                            let key = format!("{:?}", event.request_id);
                            let status = u32::try_from(event.response.status).unwrap_or(0);
                            let url = event.response.url.clone();
                            let mime_type = event.response.mime_type.clone();
                            let suspect = is_mime_suspect(&url, &mime_type);
                            let is_document =
                                format!("{:?}", event.r#type).eq_ignore_ascii_case("Document");
                            if is_document && let Ok(mut guard) = doc_status.lock() {
                                *guard = Some(u16::try_from(status).unwrap_or(u16::MAX));
                            }
                            // **响应到达即视为本次请求的等待结束**：字体与 data: 资源
                            // 在部分 Chrome 版本不回 `loadingFinished`（实测 4 个 pending：
                            // 3 个 woff2 + 1 个 data:image/svg+xml），旧实现因此每次
                            // 白等 10 s 的 L2 超时。`loadingFinished` 仍用于清理映射。
                            let was_flight =
                                flight.lock().is_ok_and(|mut guard| guard.remove(&key));
                            if was_flight {
                                counter.fetch_sub(1, Ordering::Relaxed);
                            }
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
                        }
                        NetEvent::Failed(event) => {
                            let key = format!("{:?}", event.request_id);
                            let resource_type = format!("{:?}", event.r#type);
                            let was_flight =
                                flight.lock().is_ok_and(|mut guard| guard.remove(&key));
                            if was_flight {
                                counter.fetch_sub(1, Ordering::Relaxed);
                            }
                            let tracked = meta.lock().ok().and_then(|mut guard| guard.remove(&key));
                            let (url, stored_type) = match tracked {
                                Some((url, kind)) => (url, kind),
                                None => (format!("(unknown request {key})"), resource_type),
                            };
                            let blocked = event
                                .blocked_reason
                                .as_ref()
                                .map_or_default(|reason| format!("{reason:?}"));
                            let failure = RawFailure {
                                url,
                                error_text: event.error_text.clone(),
                                blocked_reason: blocked,
                                resource_type: stored_type,
                            };
                            if let Ok(mut guard) = sink.lock() {
                                guard.failures.push(failure);
                            }
                        }
                        NetEvent::Finished(event) => {
                            let key = format!("{:?}", event.request_id);
                            let was_flight =
                                flight.lock().is_ok_and(|mut guard| guard.remove(&key));
                            if was_flight {
                                counter.fetch_sub(1, Ordering::Relaxed);
                            }
                            if let Ok(mut guard) = meta.lock() {
                                guard.remove(&key);
                            }
                        }
                    }
                }
            }));
        }
        _ => {
            // 四条网络事件流任意一条订阅失败时，不应静默冒充"没有网络失败"。
            result.navigation_error = Some("无法订阅网络事件（CDP 会话异常）".to_string());
        }
    }

    if flame_enabled {
        let _ = page.execute(ProfilerEnable::default()).await;
        let _ = page.execute(SetSamplingIntervalParams::new(200_i64)).await;
        if let Err(error) = page.execute(ProfilerStart::default()).await {
            result.flame_error = Some(format!("Profiler.start 失败：{error}"));
        }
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
        // L2 的前置条件：先等到**至少一个请求发出**（≤20 s）。冷启动并发的
        // 多个 target（CI 上 6 个移动视口同时冷启）首请求可能晚于 5 s，旧逻辑
        // 会在 about:blank 上继续 L3 与 DOM 审计，产出 h1/main 双失败假红。
        let started_navigation = wait_first_request(
            &Arc::clone(&outstanding),
            &Arc::clone(&requests_seen),
            20_000,
        )
        .await;
        if started_navigation {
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
                if let Ok(evaluation) = page.evaluate(ready::wait_script()).await
                    && let Some(value) = evaluation.value()
                {
                    // 文档未完成解析时脚本不量布局（中间态不可判）；此时把跳过
                    // 原因记入 layout_skipped，报告里可与「真的溢出」区分开。
                    if let Some(reason) = layout::skipped_reason(value) {
                        result.layout_skipped = Some(reason);
                    } else if let Some(metrics) = layout::from_l3(value) {
                        result.layout = layout::assertions(metrics);
                    }
                }
            }
        } else {
            result.navigation_error = Some(format!("导航未发出任何请求（{url}）"));
        }
    }

    // 主题断言：`theme-init.js` 若被 CSP 拦掉，静态 HTML 的 data-theme 仍是
    // 模板里的 "light"，但这里读到的会是 light——正是要抓的缺陷。
    if !options.no_js
        && result.navigation_error.is_none()
        && let Ok(evaluation) = page
            .evaluate(
                "[document.documentElement.dataset.theme || '', document.readyState].join('|')",
            )
            .await
        && let Ok(actual) = evaluation.into_value::<String>()
        && let Some((theme, state)) = actual.split_once('|')
    {
        if !theme.is_empty() {
            result.theme_actual = Some(theme.to_string());
        }
        if !state.is_empty() {
            result.ready_state = Some(state.to_string());
        }
    }

    // 性能采集：观测器已在文档解析前注入，这里读回并等 CLS 稳定窗口。
    // 采样页不跑 axe：653 KB 的注入本身会污染 TBT/LCP。
    if task.perf
        && !options.no_js
        && result.navigation_error.is_none()
        && let Ok(evaluation) = page.evaluate(perf::collect_script()).await
        && let Some(value) = evaluation.value()
    {
        result.perf = perf::parse(value, throttle);
    }

    // 火焰图：在等待窗口后滚动整页（覆盖 toc/theme 滚动处理与懒加载），
    // 再停止 Profiler 取回原始 Profile。滚动不计入 perf 指标（指标已采集完）。
    if flame_enabled {
        if result.navigation_error.is_none() {
            let _ = page.evaluate(flame::scroll_script()).await;
            tokio::time::sleep(std::time::Duration::from_millis(80)).await;
            match page.execute(ProfilerStop::default()).await {
                Ok(response) => match serde_json::to_value(&response.result.profile) {
                    Ok(profile) => result.cpu_profile = Some(profile),
                    Err(error) => {
                        if result.flame_error.is_none() {
                            result.flame_error = Some(format!("Profile 序列化失败：{error}"));
                        }
                    }
                },
                Err(error) => {
                    if result.flame_error.is_none() {
                        result.flame_error = Some(format!("Profiler.stop 失败：{error}"));
                    }
                }
            }
        } else {
            let _ = page.execute(ProfilerStop::default()).await;
            if result.flame_error.is_none() {
                result.flame_error = Some("页面未成功加载，无法采集 CPU Profile".to_string());
            }
        }
    }

    // axe：导航与就绪判定都完成后跑（它要的是稳定后的 DOM）。
    if options_axe.is_some()
        && !options.no_js
        && !task.perf
        && result.navigation_error.is_none()
        && let Ok(evaluation) = page.evaluate(axe::run_script()).await
        && let Some(value) = evaluation.value()
    {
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

    // 交互态对比度：真实鼠标移到顶栏语言按钮触发 `:hover`，再读计算样式（需脚本开启）。
    // 2026-12-30 实测缺陷：贴顶态 hover 背景是不透明浅纸底、文字被贴顶规则染白 → 浅底白字。
    // 放在 axe 之后：不干扰 axe 的初始状态；性能采样页跳过（指针移动会污染 TBT/LCP）。
    if !options.no_js && !task.perf && result.navigation_error.is_none() {
        result.contrast = hover_contrast(&page).await;
    }

    // 取导航后的 HTML：一律走 `DOM.getOuterHTML`（no-js 下 `evaluate` 已被禁掉，
    // 而 DOM 域不受脚本开关影响——这条也是 no-js 能成立的前提）。
    // `--no-dom` 跳过整页外传与 DOM 审计：MathJax 重页的渲染后 HTML 可达 5 MB，
    // 单页传输＋审计在慢盘/慢网下耗时数十秒；线上全量扫描用开关关掉。
    if result.navigation_error.is_none() && !options.no_dom {
        match outer_html(&page).await {
            Ok(html) => {
                let base =
                    url::Url::parse(base_url).or_else(|_| url::Url::parse("http://127.0.0.1/"));
                match base {
                    Ok(base) => {
                        result.dom = dom::check_html(&task.page.artifact, &html, &base);
                    }
                    Err(error) => {
                        result.navigation_error = Some(format!("base_url 非法：{error}"));
                    }
                }
                if options.no_js {
                    result.nojs = nojs::assertions(&html);
                }
            }
            Err(error) => {
                result.navigation_error = Some(format!("无法取得页面 HTML（{error}）"));
            }
        }
    }

    // 结束审计时仍未见响应的请求（排查 L2/L3 超时）：在途且未拿到响应头的 URL。
    if let (Ok(flight), Ok(meta)) = (in_flight.lock(), request_meta.lock()) {
        let mut pending: Vec<String> = flight
            .iter()
            .filter_map(|key| meta.get(key).map(|(url, _)| url.clone()))
            .collect();
        pending.sort();
        pending.dedup();
        result.pending = pending;
    }

    // 给事件任务一点时间把最后几条消息送进累加器。
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    for handle in joined {
        handle.abort();
    }
    let _ = page.close().await;

    if let Ok(guard) = console.lock() {
        result.verdict.console_all.clone_from(&guard);
        result.verdict.console_errors = guard
            .iter()
            .filter(|entry| matches!(entry.kind.as_str(), "error" | "warning" | "assert"))
            .cloned()
            .collect();
    }
    if let Ok(guard) = logs.lock() {
        result.verdict.log_all.clone_from(&guard);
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
    if let Ok(guard) = issues.lock() {
        result.verdict.issues.clone_from(&guard);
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
    if let Ok(guard) = document_status.lock() {
        result.document_status = *guard;
    }
    if let Ok(guard) = exceptions.lock() {
        result.verdict.exceptions.clone_from(&guard);
    }
    if let Ok(guard) = dialogs.lock() {
        result.verdict.dialogs.clone_from(&guard);
    }

    // 环境挂起分类（只为诊断，不改判定）：在途请求非空、且文档没解析完（下游断言
    // 都是中间态证据）或其它一切干净时，把「环境挂起」显式标出来。壳仓 quality
    // run 51584789380 的现场正属于这一类——打印计数全 0 却因主题/axe 判红。
    let defects = verdict_defects(&result);
    result.stall = ready::classify_stall(&result.pending, result.ready_state.as_deref(), defects);

    result.elapsed_ms = millis(started);
    result
}

/// 单次加载里「真实缺陷计数」之和。
///
/// 统计口径刻意包含所有会进入 `load_failed` 的项（主题不符与 axe 超标也算），
/// 因为这些正是壳仓现场把加载判红、却在失败行里打印 0 的项
/// （`失败 …：console 0 / log 0 / csp 0 / network 0 / dom 0 / nojs 0 / layout 0`）。
/// 它们只在 `stall` 的 `defects` 字段里出现，不改变失败判定本身。
fn verdict_defects(load: &LoadResult) -> usize {
    [
        load.verdict.console_errors.len(),
        load.verdict.log_errors.len(),
        load.verdict.csp_violations.len(),
        load.verdict.network_failures.len(),
        load.verdict.exceptions.len(),
        load.verdict.dialogs.len(),
        usize::from(load.navigation_error.is_some()),
        load.dom.len(),
        load.nojs.len(),
        load.layout.len(),
        load.contrast.len(),
        usize::from(theme_mismatch(load)),
        load.axe.len(),
    ]
    .into_iter()
    .fold(0usize, usize::saturating_add)
}

/// 轮询"是否已发出第一个请求"，兼容响应快到 evaluate 返回前就完成的情况。
async fn wait_first_request(
    counter: &Arc<AtomicI64>,
    seen: &Arc<AtomicUsize>,
    timeout_ms: u64,
) -> bool {
    let started = Instant::now();
    loop {
        if counter.load(Ordering::Relaxed) > 0 || seen.load(Ordering::Relaxed) > 0 {
            return true;
        }
        if started.elapsed().as_millis() >= u128::from(timeout_ms) {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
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
/// 悬停态对比度探针：鼠标移到顶栏语言按钮中心，等两帧后读计算样式并判定。
///
/// 任何一步拿不到采样都不编造结论：按钮不存在/文案被窄屏隐藏时 `TARGET_SCRIPT`
/// 返回 `skip`，直接返回空；只有 `move_mouse` 失败或 hover 未生效才显式失败，
/// 防止"探针静默失效、断言形同虚设"。
async fn hover_contrast(page: &chromiumoxide::page::Page) -> Vec<contrast::ContrastFailure> {
    let Ok(evaluation) = page.evaluate(contrast::TARGET_SCRIPT).await else {
        return Vec::new();
    };
    let Some(target) = evaluation.value() else {
        return Vec::new();
    };
    if target["skip"]
        .as_str()
        .is_some_and(|reason| !reason.is_empty())
    {
        return Vec::new();
    }
    let (Some(x), Some(y)) = (target["x"].as_f64(), target["y"].as_f64()) else {
        return Vec::new();
    };
    if let Err(error) = page
        .move_mouse(chromiumoxide::layout::Point::new(x, y))
        .await
    {
        return vec![contrast::ContrastFailure {
            rule: "contrast/hover-probe",
            detail: format!("鼠标移动到 ({x:.1},{y:.1}) 失败：{error}"),
        }];
    }
    let _ = page.evaluate(contrast::SETTLE_SCRIPT).await;
    let Ok(evaluation) = page.evaluate(contrast::MEASURE_SCRIPT).await else {
        return Vec::new();
    };
    let Some(sample) = evaluation.value() else {
        return Vec::new();
    };
    contrast::judge(sample).into_iter().collect()
}

async fn outer_html(page: &chromiumoxide::page::Page) -> Result<String, String> {
    let params = GetDocumentParams::builder().depth(-1).build();
    let document = page
        .execute(params)
        .await
        .map_err(|error| format!("DOM.getDocument 失败：{error}"))?;
    let params = GetOuterHtmlParams::builder()
        .node_id(document.result.root.node_id)
        .build();
    let html = page
        .execute(params)
        .await
        .map_err(|error| format!("DOM.getOuterHTML 失败：{error}"))?;
    Ok(html.result.outer_html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_json_has_the_required_fields() {
        let report = RunReport {
            mode: "local".to_string(),
            base_url: "http://127.0.0.1:8899/".to_string(),
            chrome_version: "HeadlessChrome/158".to_string(),
            chrome_path: "C:/chrome.exe".to_string(),
            mime_fallbacks: vec!["/weird".to_string()],
            server_received: BTreeMap::new(),
            server_respond_errors: 0,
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
                layout_skipped: None,
                contrast: Vec::new(),
                theme_actual: None,
                ready_state: None,
                pending: Vec::new(),
                stall: None,
                perf: None,
                document_status: Some(200),
                cpu_profile: None,
                flame_error: None,
            }],
            fail_on: "serious".to_string(),
            axe_threshold: axe::Threshold::default(),
            perf: Vec::new(),
            flame: None,
        };
        let json = report.to_json();
        assert_eq!(
            json["environment"]["chrome_version"],
            json!("HeadlessChrome/158")
        );
        assert_eq!(json["environment"]["mode"], json!("local"));
        assert_eq!(json["summary"]["loads"], json!(1));
        assert_eq!(json["summary"]["failed"], json!(0));
        assert_eq!(json["server"]["mime_fallbacks"][0], json!("/weird"));
        assert!(json["pages"][0]["console"].is_array());
        assert!(json["pages"][0]["console_all"].is_array());
        assert!(json["pages"][0]["log_entries"].is_array());
        assert!(json["pages"][0]["log_all"].is_array());
        assert!(json["pages"][0]["issues"].is_array());
        assert!(json["pages"][0]["network"]["failed"].is_array());
        assert_eq!(json["pages"][0]["status"], json!(200));
        assert!(json["flame"].is_null());
    }

    #[test]
    fn report_counts_failures() {
        let mut verdict = Verdict::default();
        verdict.exceptions.push("boom".to_string());
        let report = RunReport {
            mode: "local".to_string(),
            base_url: String::new(),
            chrome_version: String::new(),
            chrome_path: String::new(),
            mime_fallbacks: Vec::new(),
            server_received: BTreeMap::new(),
            server_respond_errors: 0,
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
                layout_skipped: None,
                contrast: Vec::new(),
                theme_actual: None,
                ready_state: None,
                pending: Vec::new(),
                stall: None,
                perf: None,
                document_status: None,
                cpu_profile: None,
                flame_error: None,
            }],
            fail_on: "serious".to_string(),
            axe_threshold: axe::Threshold::default(),
            perf: Vec::new(),
            flame: None,
        };
        assert_eq!(report.failed_loads(), 1);
        assert!(failed_urls(&report).is_empty());
    }
}
