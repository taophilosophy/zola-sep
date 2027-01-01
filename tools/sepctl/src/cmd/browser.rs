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
use sepctl_core::exit::{EXIT_FAIL, EXIT_INTERNAL, EXIT_OK, EXIT_SKIPPED, EXIT_USAGE};
use sepctl_core::format::OutputFormat;
#[cfg(feature = "browser")]
use serde_json::json;
use std::path::PathBuf;

/// `browser` 的全部参数（从 clap 透传）。
///
/// `target` / `profile` 仍只保留 CLI 形状：它们是 T16 的分档（full/smoke）与
/// 目标（local/demo/reading）切换，本轮固定 local + 全矩阵。
#[allow(
    dead_code,
    reason = "Args 保留完整 CLI 形状，部分字段仅由 browser 特性路径读取"
)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "Args 直接映射 clap 的布尔开关，扁平字段比引入额外包装类型更易对照"
)]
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
    /// 并发数（默认 6）。
    pub concurrency: u8,
    /// 性能抽样页数（默认 5；0 关闭）。
    pub perf_sample: Option<u8>,
    /// 主题走"跟随系统"通道（URL 不带 `?theme=`）。
    pub theme_follow: bool,
    /// 只测匹配路由。
    pub only: Option<String>,
    /// 只测某些视口（可重复给多个）。
    pub viewport: Vec<String>,
    /// 只测某主题。
    pub theme: Option<String>,
    /// 失败注入夹具目录。
    pub fixture_dir: Option<PathBuf>,
    /// 报告输出路径。
    pub out: Option<PathBuf>,
    /// 页面产物目录；默认 public（--build 时用临时构建目录）。
    pub public: Option<PathBuf>,
    /// axe-core 脚本路径；默认 tests/vendor/axe-core/axe.min.js。
    pub axe: Option<PathBuf>,
    /// 浏览器 allowlist 路径；默认 tests/browser/allowlist.toml。
    pub allowlist: Option<PathBuf>,
    /// 线上目标 `base_url`。
    pub base_url: Option<String>,
    /// 线上页面清单（sitemap XML 或每行一个 URL/路径）。
    pub urls_file: Option<PathBuf>,
    /// 只跑性能采样阶段。
    pub profile_only: bool,
    /// 火焰图输出目录。
    pub flame_dir: Option<PathBuf>,
    /// 不注入 axe-core。
    pub no_axe: bool,
    /// 跳过整页 HTML 外传与 DOM 审计。
    pub no_dom: bool,
}

/// 执行 `sepctl browser`。
pub fn run(args: &Args, format: OutputFormat) -> u8 {
    #[cfg(not(feature = "browser"))]
    {
        let _ = (args, format);
        let _: u8 = _UNUSED_EXIT_USAGE;
        super::feature_missing("browser", "browser")
    }
    #[cfg(feature = "browser")]
    {
        run_impl(args, format)
    }
}

#[cfg(feature = "browser")]
#[allow(
    clippy::too_many_lines,
    reason = "浏览器入口按预检、参数校验、目标准备、运行与报告输出顺序线性展开"
)]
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
    let viewports = match matrix::parse_viewports(&args.viewport) {
        Ok(viewports) => viewports,
        Err(message) => {
            eprintln!("error: {message}");
            return EXIT_USAGE;
        }
    };
    let themes = match &args.theme {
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

    // ── 目标模式 ────────────────────────────────────────────────────────────
    let target = args.target.as_deref().unwrap_or("local");
    let online_mode = match target {
        "local" => false,
        "online" => true,
        other => {
            eprintln!("error: --target 只接受 local / online；收到 {other:?}");
            return EXIT_USAGE;
        }
    };
    if args.flame_dir.is_some() && args.perf_sample == Some(0) {
        eprintln!("error: --flame-dir 需要 --perf-sample > 0");
        return EXIT_USAGE;
    }
    if args.no_dom && args.no_js {
        eprintln!("error: --no-dom 不能与 --no-js 同用（--no-js 的断言要读整页 HTML）");
        return EXIT_USAGE;
    }

    // ── 产物目录 / 线上目标 ──────────────────────────────────────────────────
    // `--fixture-dir` 优先：失败注入自测（ARCH §4.9）服务的是一组**故意违规**的
    // 静态页，不经过 zola，也不该受 `--build` 影响。这条路径是"报告真的会红"的唯一证据。
    let mut built_dir: Option<tempfile::TempDir> = None;
    let online = if online_mode {
        if args.build {
            eprintln!("error: --target online 不支持 --build（线上模式不重建本地产物）");
            return EXIT_USAGE;
        }
        if args.fixture_dir.is_some() {
            eprintln!("error: --target online 不支持 --fixture-dir");
            return EXIT_USAGE;
        }
        if args.public.is_some() {
            eprintln!("error: --target online 不接受 --public");
            return EXIT_USAGE;
        }
        let Some(base_raw) = args.base_url.as_deref() else {
            eprintln!("error: --target online 需要 --base-url <URL>");
            return EXIT_USAGE;
        };
        let Some(urls_path) = args.urls_file.as_deref() else {
            eprintln!("error: --target online 需要 --urls-file <sitemap|urls>");
            return EXIT_USAGE;
        };
        let text = match std::fs::read_to_string(urls_path) {
            Ok(text) => text,
            Err(error) => {
                eprintln!("error: 读不到 {}：{error}", urls_path.display());
                return EXIT_USAGE;
            }
        };
        let normalized = match matrix::normalize_base_url(base_raw) {
            Ok(value) => value,
            Err(message) => {
                eprintln!("error: {message}");
                return EXIT_USAGE;
            }
        };
        match matrix::parse_urls(&text, &normalized) {
            Ok(pages) => Some(sepctl_browser::OnlineTarget {
                base_url: normalized,
                pages,
            }),
            Err(message) => {
                eprintln!("error: {message}");
                return EXIT_USAGE;
            }
        }
    } else {
        None
    };
    let serve_root = if online.is_some() {
        PathBuf::new()
    } else if let Some(dir) = &args.fixture_dir {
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
        let root = args
            .public
            .clone()
            .unwrap_or_else(|| PathBuf::from("public"));
        if !root.is_dir() {
            eprintln!(
                "error: 找不到 {}；先跑 zola build，或用 --build",
                root.display()
            );
            return EXIT_USAGE;
        }
        root
    };

    // 非法值必须报配置错误，不能静默退回 serious——那会让拼错的
    // `--fail-on critcal` 看起来"跑了但没红"，是最难查的一类假绿。
    let fail_on = match args.fail_on.as_deref().unwrap_or("serious") {
        value @ ("critical" | "serious" | "moderate" | "any") => value.to_string(),
        other => {
            eprintln!(
                "error: --fail-on 只接受 critical / serious / moderate / any；收到 \"{other}\""
            );
            return EXIT_USAGE;
        }
    };
    // `--no-js` 下 axe 无法运行（它自己是脚本），此时不注入、也不假装跑过。
    // `--no-axe` 用于线上全量扫描：653 KB 注入会让每页首帧明显变慢。
    let axe_path = args
        .axe
        .clone()
        .unwrap_or_else(|| PathBuf::from("tests/vendor/axe-core/axe.min.js"));
    let axe_source = if args.no_js || args.no_axe {
        None
    } else {
        match std::fs::read_to_string(&axe_path) {
            Ok(source) => Some(source),
            Err(error) => {
                eprintln!("error: 读不到 {}：{error}", axe_path.display());
                return EXIT_FAIL;
            }
        }
    };
    // allowlist：过期/缺 reason/缺 issue 一律 exit 4（ARCH §6.5 的"不允许匿名豁免"）。
    let mut allow_rules: Vec<String> = Vec::new();
    let allowlist_path = args
        .allowlist
        .clone()
        .unwrap_or_else(|| PathBuf::from("tests/browser/allowlist.toml"));
    if allowlist_path.is_file() {
        match sepctl_core::allowlist::load(
            &allowlist_path,
            sepctl_core::allowlist::AllowlistKind::Browser,
        ) {
            Ok(list) => {
                if list.has_errors() {
                    for finding in &list.findings {
                        eprintln!("{}", finding.human_line());
                    }
                    eprintln!("error: allowlist 不可用；先修条目再跑");
                    return sepctl_core::exit::EXIT_INTERNAL;
                }
                allow_rules = list
                    .entries
                    .iter()
                    .filter_map(|entry| entry.fields.get("rule"))
                    .filter_map(|value| value.as_str())
                    .filter(|value| !value.is_empty())
                    .map(ToString::to_string)
                    .collect();
            }
            Err(error) => {
                eprintln!("error: {error}");
                return EXIT_FAIL;
            }
        }
    }
    let options = sepctl_browser::BrowserOptions {
        root: serve_root,
        port: args.port,
        chrome_path: Some(chrome.path.clone()),
        only: args.only.clone(),
        viewports,
        themes,
        fail_on: fail_on.clone(),
        axe_source,
        axe_threshold: sepctl_browser::axe::Threshold::from_fail_on(&fail_on),
        allow_rules,
        no_js: args.no_js,
        concurrency: usize::from(args.concurrency).clamp(1, 16),
        perf_sample: usize::from(args.perf_sample.unwrap_or(5)),
        theme_follow: args.theme_follow,
        online,
        profile_only: args.profile_only,
        flame_dir: args.flame_dir.clone(),
        no_dom: args.no_dom,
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
        Err(error) => {
            // 环境问题（Chrome 起不来、端口被占）走 4，页面判定失败走 1：
            // 两者混成一个码，CI 上会把"跑不起来"读成"主题有缺陷"。
            eprintln!("error: {}", error.message());
            return if error.exit_code() == 4 {
                EXIT_INTERNAL
            } else {
                EXIT_FAIL
            };
        }
    };
    drop(built_dir);

    let payload = report.to_json();
    if let Some(path) = &args.out {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Err(error) = write_reports(path, &payload, &report) {
            eprintln!("error: {error}");
            return EXIT_FAIL;
        }
    }

    let failed = report.failed_loads();
    let failed_perf = report.failed_perf();
    match format {
        OutputFormat::Json => println!("{payload}"),
        OutputFormat::Human => {
            println!(
                "浏览器测试（{}）：{} 次加载，{} 次失败；Chrome {}",
                report.mode,
                report.loads.len(),
                failed,
                report.chrome_version
            );
            for load in &report.loads {
                if report.load_failed(load) {
                    println!(
                        "  失败 {}：console {} / log {} / csp {} / network {} / dom {} / nojs {} / layout {} / 对比度 {}",
                        load.id,
                        load.verdict.console_errors.len(),
                        load.verdict.log_errors.len(),
                        load.verdict.csp_violations.len(),
                        load.verdict.network_failures.len(),
                        load.dom.len(),
                        load.nojs.len(),
                        load.layout.len(),
                        load.contrast.len()
                    );
                    if let Some(state) = &load.ready_state {
                        println!("    - readyState：{state}");
                    }
                    if !load.pending.is_empty() {
                        println!(
                            "    - 在途未响应请求（{}）：{}",
                            load.pending.len(),
                            load.pending.join(" , ")
                        );
                    }
                    for failure in &load.verdict.network_failures {
                        println!(
                            "    - 网络（{}）：{} {}",
                            failure.rule, failure.error_text, failure.url
                        );
                    }
                    for entry in &load.verdict.log_errors {
                        println!(
                            "    - 日志（{}）：{} {}",
                            entry.level, entry.text, entry.url
                        );
                    }
                    for entry in &load.verdict.console_errors {
                        println!(
                            "    - console（{}）：{} {}",
                            entry.kind, entry.text, entry.url
                        );
                    }
                }
            }
            if !report.perf.is_empty() {
                let missing = report
                    .perf
                    .iter()
                    .filter(|load| load.perf.is_none())
                    .count();
                println!(
                    "  性能采样 {} 条（缺失 {missing} 条，失败 {failed_perf} 条）",
                    report.perf.len()
                );
                for load in &report.perf {
                    if report.perf_failed(load) {
                        println!(
                            "    - 性能采样失败 {}：navigation={:?} flame={:?}",
                            load.id, load.navigation_error, load.flame_error
                        );
                    }
                }
            }
            if let Some(flame) = &report.flame {
                println!(
                    "  火焰图：{} 次采样，{} 个视口（目录见 --out 或汇总 JSON）",
                    flame.runs.len(),
                    flame.by_viewport.len()
                );
            }
            if !report.mime_fallbacks.is_empty() {
                println!("  MIME fallback：{}", report.mime_fallbacks.join(", "));
            }
        }
    }
    let effective_failed = if args.profile_only {
        failed.saturating_add(failed_perf)
    } else {
        failed
    };
    if effective_failed == 0 {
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
pub(crate) fn build_for_local(port: u16) -> Result<tempfile::TempDir, String> {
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
        // 大型阅读站（SEP-CN 约 4900 页）在 GitHub runner 上 zola build 可能超过
        // 2 分钟；旧上限 120 s 会让 quality 的浏览器门禁在构建阶段假失败。
        std::time::Duration::from_secs(600),
    ) {
        Ok(result) if result.success() => {}
        Ok(result) => {
            return Err(format!(
                "zola build --base-url {base} 失败（退出码 {:?}）：{}",
                result.code,
                result.stderr_tail()
            ));
        }
        Err(error) => return Err(error.to_string()),
    }
    index_search(&output)?;
    Ok(dir)
}

/// 在**被测目录**里生成 Pagefind 索引。
///
/// 为什么必须在这里做：`--build` 服务的是临时重建目录，而 `gates.toml` 原先用
/// `post_build` 把 `pagefind --site public` 挂在门禁之前——索引落在仓库的
/// `public/`，被测目录里一个索引文件都没有。QA 实测：把 pagefind 从 PATH 里
/// 剔掉，套件照样 exit 0 全绿。搜索功能等于从未被测，绿的是"没测"不是"通过"。
#[cfg(feature = "browser")]
fn index_search(output: &std::path::Path) -> Result<(), String> {
    if crate::proc::which("pagefind").is_none() {
        return Err("找不到 pagefind，无法为被测目录生成搜索索引。\n\
             继续跑下去只会得到一份\"搜索没测过\"的绿灯，所以这里直接失败。\n\
             安装（必须是 extended 构建，标准版没有中日韩分词）：\n  \
             cargo install pagefind --features extended --locked"
            .to_string());
    }
    let args = vec!["--site".to_string(), output.display().to_string()];
    match crate::proc::run_with_timeout(
        std::path::Path::new("."),
        "pagefind",
        &args,
        // 4864 页未压缩站点（browser --build 不走 --minify）在本地慢盘机器上
        // 实测索引超过 300 s；与 zola build 的 600 s 上限对齐，避免 CI 2-vCPU
        // runner 在索引阶段假失败。压缩版全量构建（site build --minify）实测 143 s。
        std::time::Duration::from_secs(600),
    ) {
        Ok(result) if result.success() => {}
        Ok(result) => {
            return Err(format!(
                "pagefind --site {} 失败（退出码 {:?}）：{}",
                output.display(),
                result.code,
                result.stderr_tail()
            ));
        }
        Err(error) => return Err(error.to_string()),
    }
    let entry = output.join("pagefind").join("pagefind.js");
    if !entry.exists() {
        return Err(format!(
            "pagefind 执行成功但 {} 不存在——索引没落到被测目录，搜索仍未被覆盖",
            entry.display()
        ));
    }
    Ok(())
}

/// 写报告三件套：`*.json` / `*.summary.md` / `*.junit.xml`（ARCH §4.8）。
///
/// 三份而不是一份，是因为三个消费者要的东西不一样：机器读 json、人读 summary、
/// CI 读 junit。只写 json 会让人为了看结论去写 jq。
#[cfg(feature = "browser")]
fn write_reports(
    path: &std::path::Path,
    payload: &serde_json::Value,
    report: &sepctl_browser::RunReport,
) -> Result<(), String> {
    let json = serde_json::to_string_pretty(payload).unwrap_or_default();
    std::fs::write(path, json).map_err(|error| format!("写 {} 失败：{error}", path.display()))?;

    let stem = path.file_stem().map_or_else(
        || "browser".to_string(),
        |stem| stem.to_string_lossy().into_owned(),
    );
    let dir = path.parent().unwrap_or_else(|| std::path::Path::new("."));

    let summary = dir.join(format!("{stem}.summary.md"));
    std::fs::write(&summary, summary_markdown(report))
        .map_err(|error| format!("写 {} 失败：{error}", summary.display()))?;

    let junit = dir.join(format!("{stem}.junit.xml"));
    std::fs::write(&junit, junit_xml(report))
        .map_err(|error| format!("写 {} 失败：{error}", junit.display()))?;
    Ok(())
}

/// 人读的汇总。
#[cfg(feature = "browser")]
#[allow(
    clippy::too_many_lines,
    reason = "汇总 Markdown 逐段对应固定报告结构，顺序展开便于与报告字段核对"
)]
fn summary_markdown(report: &sepctl_browser::RunReport) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    out.push_str("# 浏览器测试报告\n\n");
    let _ = writeln!(
        out,
        "- Chrome：`{}`（`{}`）\n- base_url：`{}`\n- 失败阈值：`{}`\n- 加载：{} 次，失败 {} 次",
        report.chrome_version,
        report.chrome_path,
        report.base_url,
        report.fail_on,
        report.loads.len(),
        report.failed_loads()
    );
    // 服务器侧计数是「浏览器没发请求 / 发了没到 / 到了没回」三者的分辨依据：
    // 页面停在 `readyState=loading` 且只有 theme-init.js 在途时，若这里 theme-init
    // 计数低于加载次数，问题在浏览器/连接层；若计数齐全但 respond_errors 非 0，问题
    // 在本地服务器写响应。2026-12-25 部署 quality_gate 假红因此可以直接判层。
    let received_total: usize = report.server_received.values().sum();
    let theme_init_seen = report
        .server_received
        .get("/js/theme-init.js")
        .copied()
        .unwrap_or(0);
    let _ = writeln!(
        out,
        "- 服务器：respond_errors={}；收到 {} 个路径 / {} 次请求（theme-init.js {} 次）\n",
        report.server_respond_errors,
        report.server_received.len(),
        received_total,
        theme_init_seen
    );
    out.push_str(
        "| 页面@视口@主题 | 请求 | 耗时 ms | console | log | csp | 网络 | DOM | noJS | 对比度 | axe(c/s/m) |\n",
    );
    out.push_str("| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n");
    for load in &report.loads {
        let critical = load
            .axe
            .iter()
            .filter(|item| item.impact == "critical")
            .count();
        let serious = load
            .axe
            .iter()
            .filter(|item| item.impact == "serious")
            .count();
        let moderate = load
            .axe
            .iter()
            .filter(|item| item.impact == "moderate")
            .count();
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} | {} | {}/{}/{} |",
            load.id,
            load.requests,
            load.elapsed_ms,
            load.verdict.console_errors.len(),
            load.verdict.log_errors.len(),
            load.verdict.csp_violations.len(),
            load.verdict.network_failures.len(),
            load.dom.len(),
            load.nojs.len(),
            load.contrast.len(),
            critical,
            serious,
            moderate
        );
    }
    let failing: Vec<&sepctl_browser::LoadResult> = report
        .loads
        .iter()
        .filter(|load| report.load_failed(load))
        .collect();
    if !failing.is_empty() {
        out.push_str("\n## 失败明细\n");
        for load in failing {
            let _ = writeln!(out, "\n### `{}`", load.id);
            if let Some(error) = &load.navigation_error {
                let _ = writeln!(out, "- 导航/axe 错误：{error}");
            }
            if let Some(state) = &load.ready_state {
                let _ = writeln!(out, "- readyState：{state}");
            }
            if !load.pending.is_empty() {
                let _ = writeln!(
                    out,
                    "- 在途未响应请求（{}）：{}",
                    load.pending.len(),
                    load.pending.join(", ")
                );
            }
            for entry in &load.verdict.csp_violations {
                let _ = writeln!(out, "- CSP：{}", entry.text);
            }
            for entry in &load.verdict.console_errors {
                let _ = writeln!(out, "- console.{}：{}", entry.kind, entry.text);
            }
            for failure in &load.verdict.network_failures {
                let _ = writeln!(
                    out,
                    "- 网络（{}）：{} {}",
                    failure.rule, failure.error_text, failure.url
                );
            }
            for item in &load.dom {
                let _ = writeln!(out, "- DOM（{}）：{}", item.rule, item.detail);
            }
            for failure in &load.nojs {
                let _ = writeln!(out, "- 静态可读性（{}）：{}", failure.rule, failure.detail);
            }
            for failure in &load.layout {
                let _ = writeln!(out, "- 布局（{}）：{}", failure.rule, failure.detail);
            }
            for failure in &load.contrast {
                let _ = writeln!(out, "- 对比度（{}）：{}", failure.rule, failure.detail);
            }
            for item in &load.axe {
                let _ = writeln!(
                    out,
                    "- axe（{}）：{} @ `{}` ×{}",
                    item.impact, item.rule, item.target, item.occurrences
                );
            }
        }
    }
    if !report.perf.is_empty() {
        out.push_str(
            "\n## 性能采样（串行、冷缓存、移动档 CPU 4× + Slow 4G）\n\n| 页面@视口 | LCP ms | CLS | TBT ms | 长任务 | 位移 | 稳定窗口 ms |\n| --- | --- | --- | --- | --- | --- | --- |\n",
        );
        for load in &report.perf {
            match &load.perf {
                Some(sample) => {
                    let _ = writeln!(
                        out,
                        "| `{}` | {} | {:.4} | {:.1} | {} | {} | {} |",
                        load.id,
                        sample
                            .lcp_ms
                            .map_or_else(|| "null".to_string(), |value| format!("{value:.1}")),
                        sample.cls,
                        sample.tbt_ms,
                        sample.long_tasks,
                        sample.shifts,
                        sample.window_ms
                    );
                }
                None => {
                    let _ = writeln!(out, "| `{}` | 采样缺失 | — | — | — | — | — |", load.id);
                }
            }
        }
    }
    if !report.mime_fallbacks.is_empty() {
        let _ = writeln!(
            out,
            "\n## MIME fallback\n\n{}",
            report.mime_fallbacks.join(", ")
        );
    }
    out
}

/// `JUnit` XML（CI 直接消费）。
#[cfg(feature = "browser")]
fn junit_xml(report: &sepctl_browser::RunReport) -> String {
    use std::fmt::Write as _;
    let failures = report.failed_loads();
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<testsuite name=\"sepctl-browser\" tests=\"{}\" failures=\"{}\" errors=\"0\">",
        report.loads.len(),
        failures
    );
    for load in &report.loads {
        let name = format!("{}@{}@{}", load.route, load.viewport, load.theme);
        if report.load_failed(load) {
            let mut message = String::new();
            if let Some(error) = &load.navigation_error {
                message.push_str(error);
            } else {
                let _ = write!(
                    message,
                    "console={} log={} csp={} network={} dom={} nojs={} layout={} contrast={} axe={}",
                    load.verdict.console_errors.len(),
                    load.verdict.log_errors.len(),
                    load.verdict.csp_violations.len(),
                    load.verdict.network_failures.len(),
                    load.dom.len(),
                    load.nojs.len(),
                    load.layout.len(),
                    load.contrast.len(),
                    load.axe.len()
                );
            }
            let _ = writeln!(
                out,
                "  <testcase name=\"{}\" time=\"{}\">\n    <failure message=\"{}\">{}\n复现：sepctl browser --only=\"{}\" --viewport {} --theme {}</failure>\n  </testcase>",
                xml_escape(&name),
                seconds_text(load.elapsed_ms),
                xml_escape(&message),
                xml_escape(&message),
                xml_escape(&load.route),
                xml_escape(&load.viewport),
                xml_escape(&load.theme)
            );
        } else {
            let _ = writeln!(
                out,
                "  <testcase name=\"{}\" time=\"{}\"/>",
                xml_escape(&name),
                seconds_text(load.elapsed_ms)
            );
        }
    }
    for load in &report.perf {
        if load.perf.is_none() {
            let _ = writeln!(
                out,
                "  <testcase name=\"perf {}@{}@{} \">\n    <failure message=\"性能采样缺失（观测器未装上或导航失败）\">复现：sepctl browser --only=\"{}\" --viewport {} --theme {}</failure>\n  </testcase>",
                xml_escape(&load.route),
                xml_escape(&load.viewport),
                xml_escape(&load.theme),
                xml_escape(&load.route),
                xml_escape(&load.viewport),
                xml_escape(&load.theme)
            );
        }
    }
    out.push_str("</testsuite>\n");
    out
}

/// 把毫秒格式化为三位小数的秒文本（与 `{:.3}` 输出逐字一致）。
#[cfg(feature = "browser")]
fn seconds_text(elapsed_ms: u64) -> String {
    let seconds = elapsed_ms.checked_div(1000).unwrap_or(0);
    let millis = elapsed_ms.checked_rem(1000).unwrap_or(0);
    format!("{seconds}.{millis:03}")
}

/// XML 转义。
#[cfg(feature = "browser")]
fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
