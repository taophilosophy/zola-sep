//! `visual`：视觉回归＋性能预算的定时巡检（specs/086 T-18）。
//!
//! 与 `browser` 的区别：`browser` 是失败即红的判定矩阵；`visual` 是**只报告**的
//! 定时巡检——首跑写基线、之后比对像素、同时记录 LCP／CLS／TBT 是否超预算。
//! 退出码语义：0 = 巡检完成（即使有差异／超预算，因为"只报告"）；
//! 1 = 环境或产物缺失（Chrome 起不来、产物不存在等），那是"没跑成"而不是"有差异"。
//!
//! **必须用本地 `base_url` 重建产物**（`--build`，默认开启）。仓库里的 `public/` 是用
//! `base_url = https://taophilosophy.github.io/zola-sep/` 构建的，直接服务它会让
//! `<link rel=stylesheet>` 全部指向线上：本机/CI 取不到样式，截出来是一张无样式的
//! 裸 HTML 图。这种图**看着"跑通了"**（有像素、有差异、体积正常），却和真实渲染无关，
//! 是最危险的一类假绿。同理，若真去取线上 CSS，又变成"本地 HTML + 线上资源"的混合测试。

#[cfg(not(feature = "browser"))]
use sepctl_core::exit::EXIT_USAGE as _UNUSED_EXIT_USAGE;
#[cfg(feature = "browser")]
use sepctl_core::exit::{EXIT_FAIL, EXIT_INTERNAL, EXIT_OK, EXIT_SKIPPED, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
use std::path::PathBuf;

/// `visual` 的全部参数。
///
/// 字段只在 `browser` 特性的 `run_impl` 里读取；默认构建下 `run` 只打一行提示并返回 2，
/// 因此按特性精确放行死代码分析，而不是整体 `#[allow(dead_code)]`（那样开着 browser
/// 特性时也失去检查）。
#[cfg_attr(
    not(feature = "browser"),
    allow(
        dead_code,
        reason = "未启用 browser 特性时 Args 只被整体忽略，字段暂不读取"
    )
)]
#[derive(Debug, Clone)]
pub struct Args {
    /// 产物目录；默认 public（`--build` 时用临时构建目录）。
    pub public: Option<PathBuf>,
    /// 监听端口。
    pub port: u16,
    /// Chrome 路径。
    pub chrome_path: Option<PathBuf>,
    /// 用例清单与预算（TOML）；默认 tests/visual.toml。
    pub cases: PathBuf,
    /// 基线目录；默认 tests/visual/baseline。
    pub baseline_dir: Option<PathBuf>,
    /// 截图输出目录；默认 reports/visual。
    pub out_dir: Option<PathBuf>,
    /// 用当前截图覆盖基线。
    pub update_baseline: bool,
    /// 逐通道容差（0–255）。
    pub tolerance: Option<u8>,
    /// 变化像素占比阈值（百分比，如 0.2）。
    pub diff_ratio: Option<f64>,
    /// 报告输出路径。
    pub out: Option<PathBuf>,
    /// 只跑指定路由（精确或前缀）。
    pub only: Option<String>,
    /// 只跑浅色或深色。
    pub theme: Option<String>,
    /// 不重建产物，直接用 `--public` 指向的目录。
    pub no_build: bool,
}

/// 执行 `sepctl visual`。
pub fn run(args: &Args, format: OutputFormat) -> u8 {
    #[cfg(not(feature = "browser"))]
    {
        let _ = (args, format);
        let _: u8 = _UNUSED_EXIT_USAGE;
        super::feature_missing("visual", "browser")
    }
    #[cfg(feature = "browser")]
    {
        run_impl(args, format)
    }
}

#[cfg(feature = "browser")]
#[allow(
    clippy::too_many_lines,
    reason = "视觉巡检主流程按预检、构建、用例筛选、运行与报告输出顺序展开"
)]
fn run_impl(args: &Args, format: OutputFormat) -> u8 {
    use sepctl_browser::{launch, matrix, visual, visualrun};

    let preflight = launch::resolve(args.chrome_path.as_deref());
    let Some(chrome) = preflight.chrome.clone() else {
        eprintln!("{}", preflight.hint());
        return EXIT_SKIPPED;
    };

    // 临时构建目录必须活到函数结束（drop 会删目录，截图就没了）。
    let mut built_dir: Option<tempfile::TempDir> = None;
    let root = if args.no_build {
        let root = args
            .public
            .clone()
            .unwrap_or_else(|| PathBuf::from("public"));
        if !root.is_dir() {
            eprintln!("error: {} 不是目录；先跑 zola build", root.display());
            return EXIT_FAIL;
        }
        root
    } else {
        // 重建：与 `browser --build` 同一条路（临时目录 + 本地 base_url），保证截图
        // 反映真实渲染，而不是"指向线上 CDN 的裸 HTML"。
        match super::browser::build_for_local(args.port) {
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
    };

    let text = match std::fs::read_to_string(&args.cases) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("error: 读不到用例文件 {}：{error}", args.cases.display());
            return EXIT_FAIL;
        }
    };
    let table: toml::Value = match toml::from_str(&text) {
        Ok(value) => value,
        Err(error) => {
            eprintln!("error: {} 不是合法 TOML：{error}", args.cases.display());
            return EXIT_USAGE;
        }
    };
    let routes = visual::parse_routes(&table);
    let budgets = visual::parse_budgets(&table);
    let (file_tolerance, file_ratio) = visual::parse_visual_settings(&table);
    let themes = match args.theme.as_deref() {
        None => vec![matrix::Theme::Light, matrix::Theme::Dark],
        Some(text) => {
            if let Some(theme) = matrix::Theme::parse(text) {
                vec![theme]
            } else {
                eprintln!("error: --theme 只接受 light / dark；收到 {text:?}");
                return EXIT_USAGE;
            }
        }
    };
    let mut cases = visual::cases(&routes, &themes);
    if let Some(filter) = args.only.as_deref() {
        cases.retain(|case| matrix::matches_only(&case.route, filter) || case.route == filter);
        if cases.is_empty() {
            eprintln!("error: --only {filter:?} 没有匹配任何路由");
            return EXIT_USAGE;
        }
    }

    let baseline_dir = args
        .baseline_dir
        .clone()
        .unwrap_or_else(visualrun::default_baseline_dir);
    let out_dir = args
        .out_dir
        .clone()
        .unwrap_or_else(visualrun::default_out_dir);
    let options = visualrun::VisualOptions {
        root,
        port: args.port,
        chrome_path: Some(chrome.path.clone()),
        cases,
        baseline_dir,
        out_dir,
        update_baseline: args.update_baseline,
        tolerance: args.tolerance.unwrap_or(file_tolerance),
        diff_ratio: args
            .diff_ratio
            .map_or(file_ratio, |percent| percent / 100.0),
        budgets,
    };

    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: 建 tokio 运行时失败：{error}");
            return EXIT_INTERNAL;
        }
    };
    let report = match runtime.block_on(visualrun::run_visual(&options)) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("error: {}", error.message());
            return error.exit_code();
        }
    };

    if let Some(path) = &args.out {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
            && let Err(error) = std::fs::create_dir_all(parent)
        {
            eprintln!("error: 建目录 {} 失败：{error}", parent.display());
            return EXIT_FAIL;
        }
        match serde_json::to_string_pretty(&report.to_json()) {
            Ok(body) => {
                if let Err(error) = std::fs::write(path, body) {
                    eprintln!("error: 写 {} 失败：{error}", path.display());
                    return EXIT_FAIL;
                }
            }
            Err(error) => {
                eprintln!("error: 序列化报告失败：{error}");
                return EXIT_FAIL;
            }
        }
    }

    let summary = format!(
        "视觉巡检完成：{} 个用例，差异 {}，首跑基线 {}，性能超预算 {}，错误 {}",
        report.results.len(),
        report.changed,
        report.new_baselines,
        report.budget_violations,
        report.errors
    );
    match format {
        OutputFormat::Json => println!("{}", report.to_json()),
        OutputFormat::Human => {
            println!("{summary}");
            for case in &report.results {
                if case.status == "same" {
                    continue;
                }
                println!(
                    "  [{}] {} ({})：{}",
                    case.status, case.route, case.theme, case.detail
                );
            }
            for detail in &report.budget_details {
                println!("  性能：{detail}");
            }
            println!("  截图输出：{}", options.out_dir.display());
            if report.new_baselines > 0 {
                println!(
                    "  提示：{} 个用例没有基线；用 --update-baseline 生成后再比对",
                    report.new_baselines
                );
            }
        }
    }
    // 临时构建目录在这里才 drop（删目录）。
    drop(built_dir);
    // 定时巡检只报告：有差异／超预算不改变退出码。
    EXIT_OK
}
