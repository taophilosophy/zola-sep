#![forbid(unsafe_code)]
#![cfg_attr(
    test,
    allow(
        clippy::arithmetic_side_effects,
        reason = "单元测试直接使用算术算式构造测试数据，失败即测试失败"
    )
)]
//! sepctl —— zola-sep 主题的唯一 CLI（D1：`scripts/` 里的门禁全部由它取代）。
//!
//! 本轮（工作包 A + B 的一部分）落地的子命令：
//!   `check-site` / `i18n` / `snapshot` / `lock` / `audit` / `gates` / `docs`
//! 其余子命令先注册成 stub（打 stderr `未实现：<子命令>` 并 `exit 4`），
//! 目的是让 `--help`、`gates.toml`、CI 的 matrix 与文档可以先对齐，再逐条填实现。
//!
//! 全局约定（ARCH §2.1）：`--format=human|json` 是 `global = true` 的，
//! 写在子命令前后都可以；json 模式下 stdout 只有**一个** JSON 对象。

mod cmd;
// `proc` 的完整入口（超时、PATH 净化、`which`）是给 T06/T07/T10 备的；
// 本波只有 `docs --check-no-legacy` 用到其中一个，其余在编译期看似"未使用"。
// 逐个函数打 `#[allow(dead_code)]` 只会让后续任务删注释时漏掉，故整模块放宽。
#[allow(
    dead_code,
    reason = "proc 的部分函数留给后续子命令接入，整模块暂不逐个标注死代码"
)]
mod proc;

use clap::{Parser, Subcommand, ValueEnum};
use sepctl_core::exit::{EXIT_INTERNAL, EXIT_USAGE, to_exit_code};
use sepctl_core::format::OutputFormat;

/// 全局输出格式。
#[derive(Copy, Clone, Debug, Default, PartialEq, Eq, ValueEnum)]
enum FormatArg {
    /// 给人看：逐条 `error:`/`warn:` + 末行汇总。
    #[default]
    Human,
    /// 给机器看：stdout 只一个 JSON 对象。
    Json,
}

impl From<FormatArg> for OutputFormat {
    fn from(value: FormatArg) -> Self {
        match value {
            FormatArg::Human => Self::Human,
            FormatArg::Json => Self::Json,
        }
    }
}

/// zola-sep 门禁工具。
#[derive(Debug, Parser)]
#[command(
    name = "sepctl",
    version,
    about = "zola-sep 主题门禁工具（唯一 CLI）",
    long_about = "取代 scripts/ 下的 Python/Bash 门禁。所有子命令都支持全局 --format=human|json；\n退出码：0 通过 / 1 门禁失败 / 2 用法错误 / 3 显式跳过 / 4 内部错误。",
    max_term_width = 100
)]
struct Cli {
    /// 输出格式：human（默认）或 json。
    #[arg(long, global = true, value_enum, default_value_t = FormatArg::Human)]
    format: FormatArg,

    /// 子命令。
    #[command(subcommand)]
    command: Command,
}

/// sepctl 的子命令（ARCH §2.2 起，新增项见各分支注释）。
#[allow(
    clippy::large_enum_variant,
    reason = "Command 由 clap derive 生成，变体大小差异来自各子命令参数形状"
)]
#[derive(Debug, Subcommand)]
enum Command {
    /// 静态资源同步：模板与 CSS 引用的文件必须在 static/ `里存在（get_url` 不报错，故需旁证）
    AssetsSync {
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// 开关 → 页面下载量表（数据来自模板的 `_enabled` 条件，非手写）
    Weights {
        /// 把表写回 content/docs/reference.md 的标记段（改文档用）。
        #[arg(long = "update-docs")]
        update_docs: bool,
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// 官方主题画廊的收录条件自检（README、2000×1000 截图、theme.toml 必需字段）
    GalleryCheck {
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// 仓库根目录白名单：按日期产生的审计／日志不许堆在根目录（规则见 CONTRIBUTING.md）
    RootDir {
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// sitemap 条目数 → Zola 30k 拆分阈值预警（2.4 万 warn / 3 万 error）
    SitemapBudget {
        /// 产物目录；默认 public。
        #[arg(default_value = "public")]
        dir: std::path::PathBuf,
        /// 站点内容目录（content/）：存在时按内容条目计数（Zola 拆分判据），否则退回 sitemap `<loc>`。
        #[arg(long)]
        content: Option<std::path::PathBuf>,
    },

    /// 校验 site.toml 契约（原 scripts/check-site.py）。
    CheckSite {
        /// 站点身份文件；默认 site.toml（缺失时回退 sep-site.toml）。
        #[arg(default_value = "site.toml")]
        file: std::path::PathBuf,
    },

    /// 每页正文第一张图 loading=lazy → eager（主题钩子 data-pagefind-body）。
    EagerFirstImage {
        /// 产物目录；默认 public。
        #[arg(default_value = "public")]
        dir: std::path::PathBuf,
    },

    /// 数据驱动烟雾断言（`[[case]]` 的 path/contains/absent）。
    Smoke {
        /// 产物目录；默认 public。
        #[arg(default_value = "public")]
        dir: std::path::PathBuf,
        /// 用例文件；默认 tests/deploy-smoke.toml。
        #[arg(long, default_value = "tests/deploy-smoke.toml")]
        cases: std::path::PathBuf,
    },

    /// 渲染后 HTML 的站内链接与锚点检查。
    Linkcheck {
        /// 产物目录；默认 public。
        #[arg(default_value = "public")]
        dir: std::path::PathBuf,
        /// 忽略表；默认 tools/linkcheck-ignore.txt。
        #[arg(long, default_value = "tools/linkcheck-ignore.txt")]
        ignore: std::path::PathBuf,
    },

    /// 站点内容级体积指标（HTML p95、MathJax/SRE gzip；阈值读 --budgets）。
    SiteMetrics {
        /// 产物目录；默认 public。
        #[arg(long, default_value = "public")]
        public: std::path::PathBuf,
        /// 主题目录（读 static 资源与 theme.toml）；默认 themes/zola-sep。
        #[arg(long, default_value = "themes/zola-sep")]
        theme: std::path::PathBuf,
        /// 预算表；默认 tests/site-budgets.toml。
        #[arg(long, default_value = "tests/site-budgets.toml")]
        budgets: std::path::PathBuf,
        /// 报告输出文件；默认 reports/metrics.json（该目录不入库，且不得落在产物目录内）。
        #[arg(long, default_value = "reports/metrics.json")]
        out: std::path::PathBuf,
    },

    /// 比对/重写结构快照（原 scripts/snapshot.py）。
    Snapshot {
        /// 用当前 public/ 重写快照。
        #[arg(long)]
        update: bool,
        /// 替代产物目录（兼容旧的 `SEPSNAP_PUBLIC`）。
        #[arg(long)]
        public: Option<std::path::PathBuf>,
    },

    /// 校验 i18n 词典与模板引用（原 scripts/check-i18n.sh）。
    I18n {
        /// 仓库根；默认当前目录。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// 跑主题夹具站点（原 scripts/fixture-build.sh）。
    Fixtures {
        /// 只跑指定用例。
        #[arg(long)]
        case: Option<String>,
        /// 保留临时站点目录并打印路径。
        #[arg(long)]
        keep: bool,
        /// 列出全部用例（id / name / 断言数）。
        #[arg(long = "list-cases")]
        list_cases: bool,
        /// zola 可执行文件路径。
        #[arg(long)]
        zola: Option<std::path::PathBuf>,
        /// 仓库根。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// JSON-LD 转义夹具（原 scripts/jsonld-fixture.sh）。
    Jsonld {
        /// 保留临时站点目录并打印路径。
        #[arg(long)]
        keep: bool,
        /// zola 可执行文件路径。
        #[arg(long)]
        zola: Option<std::path::PathBuf>,
        /// 仓库根。
        #[arg(long)]
        root: Option<std::path::PathBuf>,
    },

    /// 第三方产物完整性校验（原 scripts/verify-third-party-lock.py）。
    Lock {
        /// 打印应写入的锁文件内容。
        #[arg(long)]
        print: bool,
        /// 联网比对上游最新版本（需 --features net）。**当前未实现**：命中即 exit 4（S-08 标注）。
        #[arg(long = "check-latest")]
        check_latest: bool,
        /// 锁文件路径。
        #[arg(long = "lock")]
        lock: Option<std::path::PathBuf>,
    },

    /// 产物审计（原 tools/audit crate）。
    Audit {
        /// 产物目录；默认 public。
        #[arg(default_value = "public")]
        dir: std::path::PathBuf,
        /// 站点 `base_url；默认从` zola.toml 读。
        #[arg(long = "base-url")]
        base_url: Option<String>,
        /// 要求本地样式表与脚本带 integrity。
        #[arg(long = "expect-integrity")]
        expect_integrity: bool,
    },

    /// 模板 ←→ theme.toml 键集与默认值比对（P0-05）。
    /// 合并分片浏览器报告（不依赖 browser 特性，CI 聚合作业用）。
    BrowserMerge {
        /// 分片报告（`browser --out` 生成的 `*.json`）。
        #[arg(required = true)]
        files: Vec<std::path::PathBuf>,
        /// 输出前缀；生成 `.json` / `.summary.md` / `.junit.xml` 三份。
        #[arg(long)]
        out: std::path::PathBuf,
    },

    ThemeContract {
        /// theme.toml 路径。
        #[arg(long)]
        theme: Option<std::path::PathBuf>,
        /// 模板目录。
        #[arg(long)]
        templates: Option<std::path::PathBuf>,
        /// README 路径。
        #[arg(long)]
        readme: Option<std::path::PathBuf>,
        /// 用当前模板重写 docs/reference.md 的扩展契约段（block／component 清单）。
        #[arg(long = "update-extension-contract")]
        update_extension_contract: bool,
    },

    /// 安装侧验收：临时站点里装主题并构建两次（P0-06）。
    InstallCheck {
        /// 主题源目录；默认当前仓库。
        #[arg(long = "theme-src")]
        theme_src: Option<std::path::PathBuf>,
        /// 保留临时目录。
        #[arg(long)]
        keep: bool,
        /// 净化 PATH（剔除 node/npm/bun/python）。
        #[arg(long = "no-node-path")]
        no_node_path: bool,
        /// zola 可执行文件路径。
        #[arg(long)]
        zola: Option<std::path::PathBuf>,
    },

    /// 体积/请求数/字体字节测算（P1-02 / P1-12）。
    Metrics {
        /// 产物清单输出路径。
        #[arg(long)]
        manifest: Option<std::path::PathBuf>,
        /// 排除 pagefind/**。
        #[arg(long = "exclude-pagefind")]
        exclude_pagefind: bool,
    },

    /// 预算判定（P1-12）。
    Budgets {
        /// 预算文件；默认 budgets.toml。
        #[arg(long)]
        budgets: Option<std::path::PathBuf>,
        /// 复用一份已有的 metrics 输出。
        #[arg(long)]
        metrics: Option<std::path::PathBuf>,
    },

    /// 外链检查（P1-10 挂点，需 --features net）。
    Links {
        /// 外链 allowlist。
        #[arg(long)]
        allowlist: Option<std::path::PathBuf>,
        /// 并发数。
        #[arg(long, default_value_t = 8)]
        concurrency: u8,
        /// 单请求超时（秒）。
        #[arg(long, default_value_t = 10)]
        timeout: u8,
    },

    /// 清理 mathjax / CJK 字体（D4 / P1-07）。
    Prune {
        /// 目标目录。
        #[arg(long)]
        target: std::path::PathBuf,
        /// 删除 static/mathjax。
        #[arg(long)]
        mathjax: bool,
        /// 删除 CJK 字体。
        #[arg(long = "cjk-fonts")]
        cjk_fonts: bool,
        /// 只打印将删除的内容（默认行为）。
        #[arg(long = "dry-run")]
        dry_run: bool,
        /// 真正执行删除。
        #[arg(long)]
        yes: bool,
    },

    /// REUSE 许可覆盖检查（P1-04 挂点）。**当前未实现**：调用即 exit 4（S-08 标注）。
    Reuse {
        /// REUSE.toml 路径。
        #[arg(long)]
        reuse: Option<std::path::PathBuf>,
        /// 允许的 SPDX 标识清单。
        #[arg(long = "spdx-allow")]
        spdx_allow: Option<std::path::PathBuf>,
    },

    /// 浏览器子系统（P0-02/P0-03，需 --features browser）。
    Browser {
        /// 目标：local / online。
        #[arg(long)]
        target: Option<String>,
        /// 构建后测试。
        #[arg(long)]
        build: bool,
        /// 配置档：full / smoke。
        #[arg(long)]
        profile: Option<String>,
        /// 只做 Chrome 可用性预检。
        #[arg(long)]
        preflight: bool,
        /// 禁用 JS。
        #[arg(long = "no-js")]
        no_js: bool,
        /// 失败阈值：serious / critical / any。
        #[arg(long = "fail-on")]
        fail_on: Option<String>,
        /// 端口。
        #[arg(long, default_value_t = 8899)]
        port: u16,
        /// Chrome 可执行文件路径。
        #[arg(long = "chrome-path")]
        chrome_path: Option<std::path::PathBuf>,
        /// 并发数。
        #[arg(long, default_value_t = 6)]
        concurrency: u8,
        /// 性能抽样页数（默认 5；0 关闭）。
        #[arg(long = "perf-sample")]
        perf_sample: Option<u8>,
        /// 主题跟随系统（URL 不带 ?theme=，用 prefers-color-scheme 模拟）。
        #[arg(long = "theme-follow")]
        theme_follow: bool,
        /// 只测匹配的路径。
        #[arg(long)]
        only: Option<String>,
        /// 只测指定视口（如 375x667，可重复给多个）。
        #[arg(long)]
        viewport: Vec<String>,
        /// 只测指定主题。
        #[arg(long)]
        theme: Option<String>,
        /// 失败注入夹具目录。
        #[arg(long = "fixture-dir")]
        fixture_dir: Option<std::path::PathBuf>,
        /// 报告输出路径。
        #[arg(long = "out")]
        out: Option<std::path::PathBuf>,
        /// 页面产物目录；默认 public（--build 时用临时构建目录）。
        #[arg(long)]
        public: Option<std::path::PathBuf>,
        /// axe-core 脚本路径；默认 tests/vendor/axe-core/axe.min.js。
        #[arg(long)]
        axe: Option<std::path::PathBuf>,
        /// 浏览器 allowlist 路径；默认 tests/browser/allowlist.toml。
        #[arg(long)]
        allowlist: Option<std::path::PathBuf>,
        /// 线上目标 base_url（--target online 时必填，如 <https://taophilosophy.github.io>/）。
        #[arg(long = "base-url")]
        base_url: Option<String>,
        /// 线上页面清单文件（sitemap.xml 或每行一个 URL/路径；--target online 时必填）。
        #[arg(long = "urls-file")]
        urls_file: Option<std::path::PathBuf>,
        /// 只跑性能采样阶段（跳过页面矩阵），用于火焰图/性能专项。
        #[arg(long = "profile-only")]
        profile_only: bool,
        /// 火焰图输出目录（对性能采样页采集 CDP CPU Profile，写 folded/SVG/summary）。
        #[arg(long = "flame-dir")]
        flame_dir: Option<std::path::PathBuf>,
        /// 不注入 axe-core（线上全量扫描时可关掉以省去每页 653 KB 注入）。
        #[arg(long = "no-axe")]
        no_axe: bool,
        /// 跳过整页 HTML 的外传与 DOM 审计（线上全量扫描时省去大页面数十秒的抓取/解析）。
        #[arg(long = "no-dom")]
        no_dom: bool,
    },

    /// 视觉回归＋性能预算巡检（定时只报告；需 --features browser）。
    Visual {
        /// 产物目录；默认 public。
        #[arg(long)]
        public: Option<std::path::PathBuf>,
        /// 监听端口。
        #[arg(long, default_value = "8897")]
        port: u16,
        /// Chrome 路径。
        #[arg(long = "chrome-path")]
        chrome_path: Option<std::path::PathBuf>,
        /// 用例与预算文件；默认 tests/visual.toml。
        #[arg(long, default_value = "tests/visual.toml")]
        cases: std::path::PathBuf,
        /// 基线目录；默认 tests/visual/baseline。
        #[arg(long = "baseline-dir")]
        baseline_dir: Option<std::path::PathBuf>,
        /// 截图输出目录；默认 reports/visual。
        #[arg(long = "out-dir")]
        out_dir: Option<std::path::PathBuf>,
        /// 用当前截图覆盖基线（首次运行或确认视觉变更后使用）。
        #[arg(long = "update-baseline")]
        update_baseline: bool,
        /// 逐通道容差（0–255）。
        #[arg(long)]
        tolerance: Option<u8>,
        /// 变化像素占比阈值（百分比，如 0.2）。
        #[arg(long = "diff-ratio")]
        diff_ratio: Option<f64>,
        /// 报告输出路径。
        #[arg(long)]
        out: Option<std::path::PathBuf>,
        /// 只跑指定路由（精确或前缀）。
        #[arg(long)]
        only: Option<String>,
        /// 只跑浅色或深色。
        #[arg(long)]
        theme: Option<String>,
        /// 不重建产物，直接用 --public 指向的目录（仅当该目录是本地 `base_url` 构建时才有意义）。
        #[arg(long = "no-build")]
        no_build: bool,
    },

    /// 门禁清单（tools/gates.toml）的查询与自检。
    Gates {
        /// 只看某条腿：linux / windows / canary。
        #[arg(long)]
        leg: Option<String>,
        /// 依次执行该腿的门禁（需要 --leg）。
        #[arg(long)]
        run: bool,
        /// 只执行指定的 gate id（需要 --run；只能给一条）。
        #[arg(long)]
        only: Option<String>,
        /// 执行时跳过这些 gate（逗号分隔）；分片跑 browser 时用它排除整条。
        #[arg(long)]
        except: Option<String>,
        /// 输出各腿的差集。
        #[arg(long = "diff-legs")]
        diff_legs: bool,
        /// 自检：条数 / `timeout_min` / 可执行文件白名单 / id / run 元字符。
        #[arg(long)]
        verify: bool,
        /// 输出 Markdown 表格（追加到 $`GITHUB_STEP_SUMMARY`）。
        #[arg(long)]
        summary: bool,
    },

    /// 文档与门禁清单的一致性检查。
    Docs {
        /// 文档里的命令集与 gates.toml 集合相等。
        #[arg(long = "check-commands")]
        check_commands: bool,
        /// 文档内链接可达。**当前未实现**：命中即 exit 4（S-08 标注）。
        #[arg(long = "check-links")]
        check_links: bool,
        /// 断言仓库里已无 Python/Bash 门禁。
        #[arg(long = "check-no-legacy")]
        check_no_legacy: bool,
        /// 配合 --check-no-legacy：非空即失败（T19 才打开）。
        #[arg(long)]
        strict: bool,
    },

    /// workflow / composite action 里第三方钉值的一致性守卫。
    VendorPins {
        /// 显式检查模式（只有这一种模式，旗标用于让门禁清单自解释）。
        #[arg(long)]
        check: bool,
    },

    /// CHANGELOG / CITATION / tag 三处版本一致（P1-05）。
    VersionCheck {
        /// CHANGELOG.md 路径。
        #[arg(long)]
        changelog: Option<std::path::PathBuf>,
        /// CITATION.cff 路径。
        #[arg(long)]
        citation: Option<std::path::PathBuf>,
    },

    /// 构建缓存预算检查与安全清理（tools/target；clean 默认 dry-run，--apply 才删除）
    Cache {
        #[command(subcommand)]
        action: cmd::cache::CacheAction,
    },

    /// 站点一站式命令（init / build；GitBook、SEP-CN 或普通 Zola 站点）。
    Site {
        #[command(subcommand)]
        command: cmd::sitecmd::SiteCommand,
    },
}

/// CLI 工作线程的栈上限。
///
/// Windows 主线程默认只有 1 MiB；clap derive 在调试构建下为 18 个子命令生成的
/// 构建帧很大，增加一个参数就可能越过栈上限（实测 `sepctl --help` 栈溢出）。
/// 在独立线程以 16 MiB 栈运行 CLI，跨平台行为与退出码保持不变。
const CLI_STACK_SIZE: usize = 16 * 1024 * 1024;

fn main() -> std::process::ExitCode {
    match std::thread::Builder::new()
        .name("sepctl-cli".to_string())
        .stack_size(CLI_STACK_SIZE)
        .spawn(run_cli)
    {
        Ok(worker) => match worker.join() {
            Ok(code) => to_exit_code(code),
            Err(_) => to_exit_code(EXIT_INTERNAL),
        },
        Err(error) => {
            eprintln!("error: 无法启动 CLI 线程：{error}");
            to_exit_code(EXIT_INTERNAL)
        }
    }
}

fn run_cli() -> u8 {
    let cli = Cli::parse();
    let format: OutputFormat = cli.format.into();
    dispatch(cli.command, format)
}

/// 子命令分发。
#[allow(
    clippy::too_many_lines,
    reason = "集中分发全部 clap 子命令，拆散后不利于核对命令覆盖是否完整"
)]
fn dispatch(command: Command, format: OutputFormat) -> u8 {
    match command {
        Command::Cache { action } => cmd::cache::run(action, format),
        Command::Site { command } => cmd::sitecmd::run(command, format),
        Command::AssetsSync { root } => cmd::assets_sync::run(root.as_deref(), format),
        Command::GalleryCheck { root } => cmd::gallery::run(root.as_deref(), format),
        Command::RootDir { root } => cmd::root_dir::run(root.as_deref(), format),
        Command::SitemapBudget { dir, content } => {
            cmd::sitemap::run(&dir, content.as_deref(), format)
        }
        Command::CheckSite { file } => cmd::site::run(&file, format),
        Command::EagerFirstImage { dir } => cmd::sitecheck::run_eager(&dir, format),
        Command::Smoke { dir, cases } => cmd::sitecheck::run_smoke(&dir, &cases, format),
        Command::Linkcheck { dir, ignore } => cmd::sitecheck::run_linkcheck(&dir, &ignore, format),
        Command::SiteMetrics {
            public,
            theme,
            budgets,
            out,
        } => cmd::sitemetrics::run(&public, &theme, &budgets, &out, format),
        Command::Snapshot { update, public } => cmd::snapshot::run(update, public, format),
        Command::I18n { root } => cmd::i18n::run(root, format),
        Command::Lock {
            print,
            check_latest,
            lock,
        } => cmd::lock::run(print, check_latest, lock, format),
        Command::Audit {
            dir,
            base_url,
            expect_integrity,
        } => cmd::audit::run(&dir, base_url.as_deref(), expect_integrity, format),
        Command::Gates {
            leg,
            run,
            only,
            except,
            diff_legs,
            verify,
            summary,
        } => {
            let skip: Vec<String> = except.as_deref().map_or_default(|raw| {
                raw.split(',')
                    .map(|item| item.trim().to_string())
                    .filter(|item| !item.is_empty())
                    .collect()
            });
            if run {
                let Some(leg_name) = leg.as_deref() else {
                    eprintln!("error: --run 需要 --leg <linux|windows|canary>");
                    return sepctl_core::exit::EXIT_USAGE;
                };
                let Some(parsed) = sepctl_core::gates::Leg::parse(leg_name) else {
                    eprintln!("error: 未知的腿 {leg_name}");
                    return sepctl_core::exit::EXIT_USAGE;
                };
                cmd::gates::execute(parsed, &skip, only.as_deref(), format)
            } else {
                if only.is_some() {
                    eprintln!("error: --only 需要配合 --run 使用");
                    return sepctl_core::exit::EXIT_USAGE;
                }
                cmd::gates::run(leg.as_deref(), &skip, diff_legs, verify, summary, format)
            }
        }
        Command::Docs {
            check_commands,
            check_links,
            check_no_legacy,
            strict,
        } => cmd::docs::run(check_commands, check_links, check_no_legacy, strict, format),
        Command::Links {
            allowlist,
            concurrency,
            timeout,
        } => cmd::links::run(allowlist, concurrency, timeout, format),
        Command::Reuse { reuse, spdx_allow } => {
            cmd::reuse::run(reuse, spdx_allow.as_deref(), format)
        }
        Command::Browser {
            target,
            build,
            profile,
            preflight,
            no_js,
            fail_on,
            port,
            chrome_path,
            concurrency,
            perf_sample,
            theme_follow,
            only,
            viewport,
            theme,
            fixture_dir,
            out,
            public,
            axe,
            allowlist,
            base_url,
            urls_file,
            profile_only,
            flame_dir,
            no_axe,
            no_dom,
        } => cmd::browser::run(
            &cmd::browser::Args {
                target,
                build,
                profile,
                preflight,
                no_js,
                fail_on,
                port,
                chrome_path,
                concurrency,
                perf_sample,
                theme_follow,
                only,
                viewport,
                theme,
                fixture_dir,
                out,
                public,
                axe,
                allowlist,
                base_url,
                urls_file,
                profile_only,
                flame_dir,
                no_axe,
                no_dom,
            },
            format,
        ),
        Command::Visual {
            public,
            port,
            chrome_path,
            cases,
            baseline_dir,
            out_dir,
            update_baseline,
            tolerance,
            diff_ratio,
            out,
            only,
            theme,
            no_build,
        } => cmd::visual::run(
            &cmd::visual::Args {
                public,
                port,
                chrome_path,
                cases,
                baseline_dir,
                out_dir,
                update_baseline,
                tolerance,
                diff_ratio,
                out,
                only,
                theme,
                no_build,
            },
            format,
        ),
        Command::Fixtures {
            case,
            keep,
            list_cases,
            zola,
            root,
        } => {
            if list_cases {
                cmd::fixtures::list_cases(sepctl_core::fixtures::Suite::Fixtures, format)
            } else {
                cmd::fixtures::run_suite(
                    sepctl_core::fixtures::Suite::Fixtures,
                    case.as_deref(),
                    keep,
                    zola,
                    root,
                    format,
                )
            }
        }
        Command::Jsonld { keep, zola, root } => cmd::fixtures::run_jsonld(keep, zola, root, format),
        Command::BrowserMerge { files, out } => cmd::merge::run(&files, &out, format),
        Command::ThemeContract {
            theme,
            templates,
            readme,
            update_extension_contract,
        } => cmd::theme::run(
            &cmd::theme::Overrides {
                theme,
                templates,
                readme,
                update_extension_contract,
            },
            format,
        ),
        Command::InstallCheck {
            theme_src,
            keep,
            no_node_path,
            zola,
        } => cmd::install::run(theme_src, keep, no_node_path, zola, format),
        Command::Metrics {
            manifest,
            exclude_pagefind,
        } => cmd::metrics::run(
            std::path::Path::new("public"),
            manifest.as_deref(),
            exclude_pagefind,
            format,
        ),
        Command::Budgets { budgets, metrics } => cmd::metrics::run_budgets(
            std::path::Path::new("public"),
            budgets.as_deref(),
            metrics.as_deref(),
            format,
        ),
        Command::Prune {
            target,
            mathjax,
            cjk_fonts,
            dry_run,
            yes,
        } => cmd::prune::run(&target, mathjax, cjk_fonts, dry_run, yes, format),
        Command::VendorPins { check: _ } => cmd::vendor_pins::run(format),
        Command::VersionCheck {
            changelog,
            citation,
        } => cmd::version::run(changelog.as_deref(), citation.as_deref(), format),
        Command::Weights { update_docs, root } => {
            cmd::weights::run(update_docs, root.as_deref(), format)
        }
    }
}

/// 兜底：`--format` 的非法取值由 clap 负责（它自己就以 2 退出）。
const _: () = {
    // 编译期断言：用法错误的退出码必须是 2，写在这里防止有人改常量时忘了这两处。
    assert!(EXIT_USAGE == 2);
};
