//! 视觉回归驱动（specs/086 T-18）：起静态服务器 → 启动 Chrome → 逐用例截图＋采性能。
//!
//! 与 `run` 的分工：`run` 是"全页 × 全视口 × 双主题"的判定矩阵（失败即红），
//! 这里是"少数代表页 × 双主题 × 固定视口"的**定时巡检**（只报告，不阻断）。
//! 两者共用 `StaticServer`／`launch`／`perf`，但截图与比对只在这里做。

use crate::RunError;
use crate::perf;
use crate::visual::{self, Bitmap, Budgets, CaseResult};
use chromiumoxide::browser::{Browser, BrowserConfig};
use chromiumoxide::cdp::browser_protocol::emulation::{
    MediaFeature, SetDeviceMetricsOverrideParams, SetEmulatedMediaParams,
};
use chromiumoxide::cdp::browser_protocol::page::{
    AddScriptToEvaluateOnNewDocumentParams, CaptureScreenshotFormat, CaptureScreenshotParams,
};
use chromiumoxide::page::ScreenshotParams;
use futures_util::StreamExt;
use std::path::{Path, PathBuf};

/// 一次视觉／性能巡检的输入。
#[derive(Debug, Clone)]
pub struct VisualOptions {
    /// 产物目录（`public/`）。
    pub root: PathBuf,
    /// 监听端口。
    pub port: u16,
    /// Chrome 可执行文件。
    pub chrome_path: Option<PathBuf>,
    /// 用例矩阵。
    pub cases: Vec<visual::VisualCase>,
    /// 基线目录（不存在即"首跑"，只写报告不判红）。
    pub baseline_dir: PathBuf,
    /// 本次截图输出目录。
    pub out_dir: PathBuf,
    /// 是否用当前截图覆盖基线。
    pub update_baseline: bool,
    /// 逐通道容差。
    pub tolerance: u8,
    /// 变化占比阈值。
    pub diff_ratio: f64,
    /// 性能预算。
    pub budgets: Budgets,
}

/// 一次巡检的结果。
#[derive(Debug, Clone)]
pub struct VisualReport {
    /// 目标 `base_url`。
    pub base_url: String,
    /// Chrome 版本。
    pub chrome_version: String,
    /// 逐用例结果。
    pub results: Vec<CaseResult>,
    /// 视觉差异用例数（基线可比且超阈值）。
    pub changed: usize,
    /// 无基线（首跑）用例数。
    pub new_baselines: usize,
    /// 性能超预算用例数。
    pub budget_violations: usize,
    /// 预算违规明细。
    pub budget_details: Vec<String>,
    /// 不可比／解码失败等错误用例数。
    pub errors: usize,
}

impl VisualReport {
    /// 报告 JSON。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "base_url": self.base_url,
            "chrome_version": self.chrome_version,
            "case_count": self.results.len(),
            "changed": self.changed,
            "new_baselines": self.new_baselines,
            "budget_violations": self.budget_violations,
            "budget_details": self.budget_details,
            "errors": self.errors,
            "cases": self.results.iter().map(CaseResult::to_json).collect::<Vec<_>>(),
        })
    }
}

/// 跑一次视觉回归与性能预算巡检（定时任务用；失败只报告）。
///
/// # Errors
///
/// 没有任何视觉用例、产物目录不存在、静态服务器启动失败、找不到 Chrome、
/// 浏览器启动失败或 profile 目录创建失败时返回错误。
#[allow(
    clippy::too_many_lines,
    reason = "视觉巡检主循环需串联截图、基线比对、预算判定与多路累计状态，拆分需共享可变计数器"
)]
pub async fn run_visual(options: &VisualOptions) -> Result<VisualReport, RunError> {
    use crate::{launch, server};

    if options.cases.is_empty() {
        return Err(RunError::Fail("没有任何视觉用例".to_string()));
    }
    if !options.root.is_dir() {
        return Err(RunError::Fail(format!(
            "{} 不是目录；先跑 zola build",
            options.root.display()
        )));
    }
    let server =
        server::StaticServer::start(&options.root, options.port).map_err(RunError::Internal)?;
    let base_url = server.base_url();

    let profile = crate::profile_dir().map_err(RunError::Internal)?;
    let resolved = launch::resolve(options.chrome_path.as_deref());
    let chrome = resolved
        .chrome
        .ok_or_else(|| "找不到 Chrome/Chromium；用 --chrome-path 或装一份".to_string())?;
    let config = BrowserConfig::builder()
        .chrome_executable(&chrome.path)
        .user_data_dir(&profile)
        .args(launch::launch_args(&profile))
        .request_timeout(std::time::Duration::from_secs(120))
        .launch_timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|error| format!("Chrome 启动配置不合法：{error}"))?;
    let (mut browser, mut handler) = Browser::launch(config)
        .await
        .map_err(|error| RunError::Internal(format!("启动 Chrome 失败：{error}")))?;
    let handler_task = tokio::spawn(async move { while handler.next().await.is_some() {} });
    let version = browser
        .version()
        .await
        .map_or_else(|_| "unknown".to_string(), |value| value.product);

    let mut results: Vec<CaseResult> = Vec::with_capacity(options.cases.len());
    let mut changed = 0usize;
    let mut new_baselines = 0usize;
    let mut errors = 0usize;
    let mut budget_details = Vec::new();

    for case in &options.cases {
        let name = visual::baseline_name(&case.route, case.theme);
        let out_path = options.out_dir.join(&name);
        let base_path = options.baseline_dir.join(&name);
        let mut result = CaseResult {
            route: case.route.clone(),
            theme: case.theme.as_str().to_string(),
            screenshot: out_path.clone(),
            lcp_ms: None,
            cls: 0.0,
            tbt_ms: 0.0,
            diff: None,
            status: "error",
            detail: String::new(),
        };
        let url = format!("{base_url}{}", case.route.trim_start_matches('/'));
        match capture(&browser, &url, case, options).await {
            Ok((bitmap, sample)) => {
                result.lcp_ms = sample.lcp_ms;
                result.cls = sample.cls;
                result.tbt_ms = sample.tbt_ms;
                if let Err(error) = visual::write_bitmap_png(&bitmap, &out_path) {
                    result.status = "error";
                    result.detail = error;
                    errors = errors.saturating_add(1);
                } else if bitmap.is_blank() {
                    // 纯色截图 = 没截到内容（白屏／CSP 全拦），如实登记而不是当"没变化"。
                    result.status = "error";
                    result.detail = "截图为纯色（页面可能白屏）".to_string();
                    errors = errors.saturating_add(1);
                } else if options.update_baseline {
                    match visual::write_bitmap_png(&bitmap, &base_path) {
                        Ok(()) => {
                            result.status = "baseline";
                            result.detail = format!("已写入基线 {}", base_path.display());
                            new_baselines = new_baselines.saturating_add(1);
                        }
                        Err(error) => {
                            result.status = "error";
                            result.detail = error;
                            errors = errors.saturating_add(1);
                        }
                    }
                } else if !base_path.is_file() {
                    result.status = "baseline";
                    result.detail = format!(
                        "首跑：无基线 {}（用 --update-baseline 生成）",
                        base_path.display()
                    );
                    new_baselines = new_baselines.saturating_add(1);
                } else {
                    match tokio::fs::read(&base_path)
                        .await
                        .map_err(|error| format!("读基线失败：{error}"))
                        .and_then(|bytes| visual::decode_png(&bytes))
                    {
                        Ok(base) => match visual::compare(&base, &bitmap, options.tolerance) {
                            Ok(diff) => {
                                if diff.ratio > options.diff_ratio {
                                    result.status = "changed";
                                    result.detail = format!(
                                        "{}/{} 像素变化（{:.3}% > 阈值 {:.3}%）",
                                        diff.changed,
                                        diff.total,
                                        diff.ratio * 100.0,
                                        options.diff_ratio * 100.0
                                    );
                                    changed = changed.saturating_add(1);
                                } else {
                                    result.status = "same";
                                    result.detail = format!(
                                        "{}/{} 像素变化（{:.3}%）",
                                        diff.changed,
                                        diff.total,
                                        diff.ratio * 100.0
                                    );
                                }
                                result.diff = Some(diff);
                            }
                            Err(error) => {
                                result.status = "error";
                                result.detail = error;
                                errors = errors.saturating_add(1);
                            }
                        },
                        Err(error) => {
                            result.status = "error";
                            result.detail = error;
                            errors = errors.saturating_add(1);
                        }
                    }
                }
                let violations = options
                    .budgets
                    .check(sample.lcp_ms, sample.cls, sample.tbt_ms);
                if !violations.is_empty() {
                    let detail = format!(
                        "{} {}：{}",
                        case.route,
                        case.theme.as_str(),
                        violations.join("；")
                    );
                    budget_details.push(detail.clone());
                    result.detail = if result.detail.is_empty() {
                        format!("性能超预算：{}", violations.join("；"))
                    } else {
                        format!("{}；性能超预算：{}", result.detail, violations.join("；"))
                    };
                }
            }
            Err(error) => {
                result.status = "error";
                result.detail = error;
                errors = errors.saturating_add(1);
            }
        }
        results.push(result);
    }

    let budget_violations = budget_details.len();
    let _ = browser.close().await;
    handler_task.abort();
    drop(server);
    let _ = tokio::fs::remove_dir_all(&profile).await;

    Ok(VisualReport {
        base_url,
        chrome_version: version,
        results,
        changed,
        new_baselines,
        budget_violations,
        budget_details,
        errors,
    })
}

/// 截一页：设视口 → 设主题 → 注入观测器 → 导航 → 等就绪 → 采性能 → 截图。
async fn capture(
    browser: &Browser,
    url: &str,
    case: &visual::VisualCase,
    options: &VisualOptions,
) -> Result<(Bitmap, perf::PerfSample), String> {
    let page = browser
        .new_page("about:blank")
        .await
        .map_err(|error| format!("无法创建 Target：{error}"))?;
    // 视口必须在导航前设好；DPR 固定 1（跨 runner 的 DPR 差异会让截图整体缩放）。
    if let Ok(params) = SetDeviceMetricsOverrideParams::builder()
        .width(i64::from(case.viewport.width))
        .height(i64::from(case.viewport.height))
        .device_scale_factor(1.0)
        .mobile(false)
        .build()
    {
        let _ = page.execute(params).await;
    }
    // 主题走 `?theme=`（theme-init.js 先读查询参数），同时把系统的 prefers-color-scheme
    // 对齐到同一值——两路一致，才不会出现"标记深色但渲染浅色"的截图。
    let media = SetEmulatedMediaParams::builder()
        .media("screen")
        .feature(MediaFeature::new(
            "prefers-color-scheme",
            case.theme.as_str(),
        ))
        .build();
    let _ = page.execute(media).await;
    if let Ok(params) = AddScriptToEvaluateOnNewDocumentParams::builder()
        .source(perf::observer_script())
        .build()
    {
        let _ = page.execute(params).await;
    }
    let separator = if url.contains('?') { '&' } else { '?' };
    let target = format!("{url}{separator}theme={}", case.theme.as_str());
    page.goto(&target)
        .await
        .map_err(|error| format!("导航失败（{target}）：{error}"))?;
    let ready = page
        .evaluate(crate::ready::wait_script())
        .await
        .map_err(|error| format!("就绪判定失败：{error}"))?;
    if ready.value().is_none() {
        return Err("就绪判定没有返回值（脚本可能被 CSP 拦掉）".to_string());
    }
    let sample = match page.evaluate(perf::collect_script()).await {
        Ok(evaluation) => evaluation
            .value()
            .and_then(|value| perf::parse(value, "visual"))
            .unwrap_or_default(),
        Err(error) => return Err(format!("性能采集失败：{error}")),
    };
    // 截图前把滚动位置归零：页面若有滚动记忆，第二次运行会截到不同位置。
    let _ = page.evaluate("window.scrollTo(0, 0); void 0").await;
    ensure_stylesheets_loaded(&page).await?;
    tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    let bytes = page
        .screenshot(ScreenshotParams {
            cdp_params: CaptureScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .build(),
            full_page: Some(false),
            omit_background: Some(false),
        })
        .await
        .map_err(|error| format!("截图失败：{error}"))?;
    let bitmap = visual::decode_png(&bytes)?;
    let _ = page.close().await;
    let _ = options;
    Ok((bitmap, sample))
}

/// 渲染健全性探针：样式表必须真的加载进来。产物若用线上 `base_url` 构建而本地服务，
/// CSS 全 404，截出来是无样式裸 HTML——有像素、有体积、看着“跑通了”，却和真实
/// 渲染无关。宁可这一页报 error，也不能让它变成一张假的基线。
async fn ensure_stylesheets_loaded(page: &chromiumoxide::page::Page) -> Result<(), String> {
    let probe = page
        .evaluate(perf::render_probe_script())
        .await
        .map_err(|error| format!("渲染探针失败：{error}"))?;
    let probe = probe.value().cloned().unwrap_or_default();
    let css_links = probe
        .get("cssLinks")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let sheets = probe
        .get("sheets")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let loaded = probe
        .get("loaded")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    let cross_origin = probe
        .get("crossOrigin")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);
    if cross_origin > 0.0 {
        return Err(format!(
            "样式表跨源（{cross_origin}/{css_links} 张不在当前站点源内）：\
             产物是用线上 base_url 构建的，本地服务它等于「本地 HTML + 线上资源」的混合测试；\
             去掉 --no-build 让 sepctl 用本地地址重建"
        ));
    }
    if css_links > 0.0 && loaded <= 0.0 {
        return Err(format!(
            "样式表未生效（<link rel=stylesheet> {css_links} 个，实际可读 0 个）：\
             产物资源缺失；去掉 --no-build 让 sepctl 用本地地址重建"
        ));
    }
    if sheets <= 0.0 {
        return Err("页面没有任何样式表：产物缺少主题资源，截图无法用于视觉回归".to_string());
    }
    Ok(())
}

/// 基线目录的默认位置（相对仓库根）。
#[must_use]
pub fn default_baseline_dir() -> PathBuf {
    PathBuf::from("tests/visual/baseline")
}

/// 截图输出目录的默认位置（相对仓库根）。
#[must_use]
pub fn default_out_dir() -> PathBuf {
    PathBuf::from("reports/visual")
}

/// 把 `Path` 归一成字符串（错误消息用）。
#[must_use]
pub fn display(path: &Path) -> String {
    path.display().to_string()
}
