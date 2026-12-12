//! `browser`：浏览器子系统入口（T10/T11）。
//!
//! 三种模式：
//!   * `--preflight`：只做 Chrome 可用性预检，输出 JSON，找不到就 **退出 3**；
//!   * `--build`：用 `http://127.0.0.1:<port>/` 重建产物到**临时目录**再测
//!     （ARCH §9-6 点名的头号坑：直接服务现有 `public/` 会变成"本地 HTML + 线上资源"
//!     的混合测试，因为 `get_url` 输出的是线上绝对 URL）；
//!   * 默认：直接服务 `public/`。
//!
//! feature 门在 `main.rs` 里：默认构建下 `browser` 打提示并退出 2（配置错误），
//! 编进来但没实现才退出 4。混为一谈会让 CI 把"忘记带 --features browser"当成跳过。

#[cfg(not(feature = "browser"))]
use sepctl_core::exit::EXIT_USAGE as _UNUSED_EXIT_USAGE;
#[cfg(feature = "browser")]
use sepctl_core::exit::{EXIT_FAIL, EXIT_OK, EXIT_SKIPPED, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
#[cfg(feature = "browser")]
use serde_json::json;
use std::path::PathBuf;

/// `browser` 的全部参数（从 clap 透传）。
///
/// 少数字段（`target`/`profile`/`no_js`/`concurrency`/`axe_sample`/`perf_sample`/`fixture_dir`）
/// 本轮只保留 CLI 形状而不使用：它们属于 T12/T13 的实现面，先让 gates.toml 与文档能写全。
#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Args {
    /// 目标：local / demo / reading（本轮只用 local）。
    pub target: Option<String>,
    /// 构建后再测。
    pub build: bool,
    /// 配置档（本轮忽略，保留 CLI 形状）。
    pub profile: Option<String>,
    /// 只做预检。
    pub preflight: bool,
    /// 禁用 JS（本轮忽略）。
    pub no_js: bool,
    /// 失败阈值。
    pub fail_on: Option<String>,
    /// 监听端口。
    pub port: u16,
    /// Chrome 路径。
    pub chrome_path: Option<PathBuf>,
    /// 并发（本轮顺序执行，字段保留）。
    pub concurrency: u8,
    /// axe 抽样（本轮未实现）。
    pub axe_sample: Option<u8>,
    /// 性能抽样（本轮未实现）。
    pub perf_sample: Option<u8>,
    /// 只测匹配路由。
    pub only: Option<String>,
    /// 只测某视口。
    pub viewport: Option<String>,
    /// 只测某主题。
    pub theme: Option<String>,
    /// 失败注入夹具目录（本轮未实现）。
    pub fixture_dir: Option<PathBuf>,
    /// 报告输出路径。
    pub out: Option<PathBuf>,
}

/// 执行 `sepctl browser`。
pub fn run(args: Args, format: OutputFormat) -> u8 {
    #[cfg(not(feature = "browser"))]
    {
        let _ = (&args, format);
        let _: u8 = _UNUSED_EXIT_USAGE;
        super::feature_missing("browser", "browser")
    }
    #[cfg(feature = "browser")]
    {
        run_impl(&args, format)
    }
}

#[cfg(feature = "browser")]
fn run_impl(args: &Args, format: OutputFormat) -> u8 {
    use sepctl_browser::{launch, matrix};

    // ── 预检 ────────────────────────────────────────────────────────────────
    let preflight = launch::resolve(args.chrome_path.as_deref());
    if args.preflight {
        let payload = json!({
            "chrome": preflight.chrome.as_ref().map(|chrome| json!({
                "path": chrome.path.display().to_string(),
                "version": chrome.version,
                "source": chrome.source,
            })),
            "available": preflight.ok(),
            "tried": preflight.tried,
        });
        match format {
            OutputFormat::Json => println!("{payload}"),
            OutputFormat::Human => match &preflight.chrome {
                Some(chrome) => println!(
                    "Chrome 可用：{}（{}，来源 {}）",
                    chrome.path.display(),
                    chrome.version,
                    chrome.source
                ),
                None => eprintln!("{}", preflight.hint()),
            },
        }
        return if preflight.ok() {
            EXIT_OK
        } else {
            EXIT_SKIPPED
        };
    }
    let Some(chrome) = preflight.chrome.clone() else {
        // 找不到浏览器是"环境缺失"，按 ARCH 用 3；但必须把原因说清楚。
        eprintln!("{}", preflight.hint());
        return EXIT_SKIPPED;
    };

    // ── 视口 / 主题 ─────────────────────────────────────────────────────────
    let viewports = match &args.viewport {
        None => matrix::DEFAULT_VIEWPORTS.to_vec(),
        Some(text) => match matrix::Viewport::parse(text) {
            Some(viewport) => vec![viewport],
            None => {
                eprintln!("error: --viewport 需要 WxH，例如 375x667；收到 {text:?}");
                return EXIT_USAGE;
            }
        },
    };
    let themes = match &args.theme {
        None => vec![matrix::Theme::Light, matrix::Theme::Dark],
        Some(text) => match matrix::Theme::parse(text) {
            Some(theme) => vec![theme],
            None => {
                eprintln!("error: --theme 只接受 light / dark；收到 {text:?}");
                return EXIT_USAGE;
            }
        },
    };

    // ── 产物目录 ────────────────────────────────────────────────────────────
    // `--fixture-dir` 优先：失败注入自测（ARCH §4.9）服务的是一组**故意违规**的
    // 静态页，不经过 zola，也不该受 `--build` 影响。这条路径是"报告真的会红"的唯一证据。
    let mut built_dir: Option<tempfile::TempDir> = None;
    let serve_root = if let Some(dir) = &args.fixture_dir {
        if !dir.is_dir() {
            eprintln!("error: --fixture-dir {} 不是目录", dir.display());
            return EXIT_USAGE;
        }
        dir.clone()
    } else if args.build {
        match build_for_local(args.port) {
            Ok(dir) => {
                let path = dir.path().join("public");
                built_dir = Some(dir);
                path
            }
            Err(message) => {
                eprintln!("error: {message}");
                return EXIT_FAIL;
            }
        }
    } else {
        let root = std::path::Path::new("public").to_path_buf();
        if !root.is_dir() {
            eprintln!("error: 找不到 public/；先跑 zola build，或用 --build");
            return EXIT_USAGE;
        }
        root
    };

    let options = sepctl_browser::BrowserOptions {
        root: serve_root,
        port: args.port,
        chrome_path: Some(chrome.path.clone()),
        only: args.only.clone(),
        viewports,
        themes,
        fail_on: args
            .fail_on
            .clone()
            .unwrap_or_else(|| "serious".to_string()),
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: 无法创建 tokio runtime：{error}");
            return EXIT_FAIL;
        }
    };
    let report = match runtime.block_on(sepctl_browser::run(&options)) {
        Ok(report) => report,
        Err(message) => {
            eprintln!("error: {message}");
            return EXIT_FAIL;
        }
    };
    drop(built_dir);

    let payload = report.to_json();
    if let Some(path) = &args.out {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let text = serde_json::to_string_pretty(&payload).unwrap_or_default();
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("error: 写报告失败 {}：{error}", path.display());
            return EXIT_FAIL;
        }
    }

    let failed = report.failed_loads();
    match format {
        OutputFormat::Json => println!("{payload}"),
        OutputFormat::Human => {
            println!(
                "浏览器测试：{} 次加载，{} 次失败；Chrome {}",
                report.loads.len(),
                failed,
                report.chrome_version
            );
            for load in &report.loads {
                if load.navigation_error.is_some() || load.verdict.failed() {
                    println!(
                        "  失败 {}：console {} / log {} / csp {} / network {}",
                        load.id,
                        load.verdict.console_errors.len(),
                        load.verdict.log_errors.len(),
                        load.verdict.csp_violations.len(),
                        load.verdict.network_failures.len()
                    );
                }
            }
            if !report.mime_fallbacks.is_empty() {
                println!("  MIME fallback：{}", report.mime_fallbacks.join(", "));
            }
        }
    }
    if failed == 0 {
        EXIT_OK
    } else {
        EXIT_FAIL
    }
}

/// 用本地 `http://127.0.0.1:<port>/` 重建产物到临时目录。
///
/// 为什么不直接 `zola build --base-url` 覆盖 `public/`：那会把仓库里的产物换成
/// 本地绝对 URL，之后 `audit`/`snapshot` 拿到的就是"本地味道"的产物。
/// 用 `--output-dir` 落到临时目录，仓库的 `public/` 保持干净。
#[cfg(feature = "browser")]
fn build_for_local(port: u16) -> Result<tempfile::TempDir, String> {
    let dir = tempfile::Builder::new()
        .prefix("sepctl-browser-build-")
        .tempdir()
        .map_err(|error| format!("无法创建临时构建目录：{error}"))?;
    let output = dir.path().join("public");
    let base = format!("http://127.0.0.1:{port}/");
    let args: Vec<String> = vec![
        "build".to_string(),
        "--base-url".to_string(),
        base.clone(),
        "--output-dir".to_string(),
        output.display().to_string(),
    ];
    match crate::proc::run_with_timeout(
        std::path::Path::new("."),
        "zola",
        &args,
        std::time::Duration::from_secs(120),
    ) {
        Ok(result) if result.success() => Ok(dir),
        Ok(result) => Err(format!(
            "zola build --base-url {base} 失败（退出码 {:?}）：{}",
            result.code,
            result.stderr_tail()
        )),
        Err(error) => Err(error.to_string()),
    }
}
