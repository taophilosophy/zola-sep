//! 主题契约夹具：在临时目录搭最小站点，逐条验证主题的回退路径。
//!
//! 迁移自 `scripts/fixture-build.sh`（554 行）与 `scripts/jsonld-fixture.sh`（52 行）。
//!
//! ## 为什么要有"先有清单，再有实现"的顺序
//!
//! bash 版的语义全在 `set -e` + `grep -q` 的线性控制流里，读起来像脚本而不像契约。
//! 迁移时先把每个 case 的「造什么站点 → 断言什么 → 期望什么」抄成 `CaseSpec` 常量
//! （`id` / `name` / `assertions`），`fixtures --list-cases` 就是这份常量的投影。
//! 清单与 §3.1 的用例表对不上时，先停下来说清楚，而不是凭印象补一条断言。
//!
//! ## 与 bash 版的两处有意差异（都在报告里单列）
//!
//! 1. **不再调 `python3`**：F7/F13 原本调 `scripts/check-site.py` 判"必须拒绝"，
//!    现在直接进程内调 `crate::site::check_file`。这是 `fixture-build.sh:9-10`
//!    的 `PYTHON` 依赖被彻底消灭的地方。
//! 2. **`make_theme` 不整份复制 `static/`**：`static/mathjax/` 有 17 MB，
//!    16 个 case × 复制 = 数百 MB、耗时数十秒。改为「一次复制 + 硬链接树」，
//!    并把 `static/mathjax` 换成**一个 0 字节的 `tex-svg.js` 桩**——因为
//!    `templates/partials/head.html:37` 会 `get_url('mathjax/tex-svg.js')`，
//!    文件不存在构建立刻失败。夹具从不断言 `MathJax` 内容，桩不影响任何断言。

pub mod site;

use crate::format::{Finding, Level};
use std::path::{Path, PathBuf};
use tempfile::TempDir;
use walkdir::WalkDir;

// ── 数据模型 ─────────────────────────────────────────────────────────────────────

/// 一个文件的内容。
#[derive(Debug, Clone, Copy)]
pub enum Body {
    /// 文本（一律 UTF-8 + `\n` 行尾）。
    Text(&'static str),
    /// 二进制（F5 的 1×1 PNG）。
    Bytes(&'static [u8]),
}

/// 「写一个文件」。
#[derive(Debug, Clone, Copy)]
pub struct Write {
    /// 相对站点根的路径（posix 风格，内部会转成 OS 分隔符）。
    pub path: &'static str,
    /// 内容。
    pub body: Body,
}

/// 构造一个文本写入。
#[must_use]
pub const fn text(path: &'static str, body: &'static str) -> Write {
    Write {
        path,
        body: Body::Text(body),
    }
}

/// 构造一个二进制写入。
#[must_use]
pub const fn bytes(path: &'static str, body: &'static [u8]) -> Write {
    Write {
        path,
        body: Body::Bytes(body),
    }
}

/// 一条断言。
#[derive(Debug, Clone, Copy)]
pub enum Assert {
    /// 站点内相对路径存在。
    FileExists(&'static str),
    /// 一组相对路径**全部**存在（ARCH §3.1 把它们算作同一条断言，编号也共用）。
    FilesExist(&'static [&'static str]),
    /// 站点内相对路径包含子串。
    Contains(&'static str, &'static str),
    /// 站点内相对路径不含子串。
    NotContains(&'static str, &'static str),
    /// `public/` 下**任何**文件都不含子串。
    TreeNotContains(&'static str),
    /// `sep-site.toml` 类契约文件必须被 check-site 拒绝（退出非零语义）。
    SiteRejects(&'static str),
    /// 二选一：构建失败，**或** `public/` 干净。对齐 bash 的 `if build_ok` 分支。
    BuildFailsOrTreeClean(&'static str),
    /// 构建必须失败，且 stderr 含指定子串（配置 fail-fast 的负向夹具，T-14）。
    BuildFailsWith(&'static str),
}

/// 带编号的断言（编号写进结构体，失败信息里带上它，便于对着用例表定位）。
#[derive(Debug, Clone, Copy)]
pub struct Assertion {
    /// 形如 `F8-④`。
    pub code: &'static str,
    /// 判定内容。
    pub check: Assert,
}

/// 一个阶段：写文件 → （可选）构建 → 跑断言。
#[derive(Debug, Clone, Copy)]
pub struct Phase {
    /// 本阶段要写的文件（在 setup 之上覆盖）。
    pub writes: &'static [Write],
    /// 本阶段是否要跑 `zola build`。F7 是 `false`（只做契约校验，不构建）。
    pub build: bool,
    /// 本阶段的断言。
    pub assertions: &'static [Assertion],
}

/// 一个夹具用例。
#[derive(Debug, Clone, Copy)]
pub struct CaseSpec {
    /// 归属子命令。
    pub suite: Suite,
    /// 用例编号（`F1` … `F14`）。
    pub id: &'static str,
    /// 临时站点目录名（也用于 `--only` 匹配）。
    pub name: &'static str,
    /// 主题在 `themes/` 下的目录名（F1 故意改名）。
    pub theme_name: &'static str,
    /// 站点初始文件。
    pub setup: &'static [Write],
    /// 阶段列表。
    pub phases: &'static [Phase],
}

/// 子命令归属。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Suite {
    /// `sepctl fixtures`（F1–F13）。
    Fixtures,
    /// `sepctl jsonld`（F14）。
    Jsonld,
}

impl CaseSpec {
    /// 断言总数（`--list-cases` 用它做交叉校验）。
    #[must_use]
    pub fn assertion_count(&self) -> usize {
        self.phases.iter().map(|phase| phase.assertions.len()).sum()
    }

    /// 构建次数（F7 为 0）。ARCH §3.1 用它核对"16 次 zola build"。
    #[must_use]
    pub fn build_count(&self) -> usize {
        self.phases.iter().filter(|phase| phase.build).count()
    }
}

// ── 用例表 ───────────────────────────────────────────────────────────────────────

const fn a(code: &'static str, check: Assert) -> Assertion {
    Assertion { code, check }
}

macro_rules! phase {
    ($writes:expr, $build:expr, [$($assertion:expr),* $(,)?]) => {
        Phase { writes: $writes, build: $build, assertions: &[$($assertion),*] }
    };
}

/// 全部用例（F1–F14）。顺序即执行顺序。
pub const CASES: &[CaseSpec] = &[
    // F1：主题目录改名 + 无 sep-site.toml。验证"主题仍可单独使用"。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F1",
        name: "renamed",
        theme_name: "renamed-sep",
        setup: &[
            text("zola.toml", site::F1_ZOLA),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a("F1-①", Assert::FileExists("public/index.html")),
                a("F1-②", Assert::Contains("public/index.html", "Fixture")),
                a("F1-③", Assert::Contains("public/index.html", "首页")),
                // 首页按设计不显示侧栏（specs/079）；目录文案出现在正文页的侧栏里。
                a(
                    "F1-④",
                    Assert::NotContains("public/index.html", "has-sidebar")
                ),
                a(
                    "F1-⑤",
                    Assert::NotContains("public/index.html", "googletagmanager")
                ),
            ]
        )],
    },
    // F2：RTL 双语 + 站点 i18n 差量覆盖。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F2",
        name: "rtl",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F2_ZOLA),
            text("i18n/zh.toml", site::F2_I18N_ZH),
            text("content/_index.md", site::HOME_ZH),
            text("content/_index.ar.md", site::F2_HOME_AR),
            // 正文页用于验证「本页目录」文案的站点差量；首页按设计不渲染右栏。
            text("content/page.md", site::F2_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F2-①",
                    Assert::FilesExist(&["public/index.html", "public/ar/index.html"])
                ),
                a(
                    "F2-②",
                    Assert::Contains("public/ar/index.html", "dir=\"rtl\"")
                ),
                a("F2-③", Assert::Contains("public/page/index.html", "检索")),
                a(
                    "F2-④",
                    Assert::NotContains("public/index.html", "googletagmanager")
                ),
            ]
        )],
    },
    // F3：Analytics 最小配置。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F3",
        name: "analytics",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F3_ZOLA),
            text("sep-site.toml", site::F3_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F3-①",
                    Assert::Contains(
                        "public/index.html",
                        "name=\"sep-analytics\" content=\"G-TEST123456\""
                    )
                ),
                a(
                    "F3-②",
                    Assert::Contains("public/index.html", "js/analytics.js")
                ),
                a("F3-③", Assert::NotContains("public/index.html", "<script>")),
            ]
        )],
    },
    // F4a：config.extra 回退（站点没有 sep-site.toml）。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F4a",
        name: "analytics-extra",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F4A_ZOLA),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [a(
                "F4a-①",
                Assert::Contains(
                    "public/index.html",
                    "name=\"sep-analytics\" content=\"G-EXTRA123456\""
                )
            )]
        )],
    },
    // F4b：站点优先；非法 ID 不再回退 config.extra。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F4b",
        name: "analytics-invalid",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F4A_ZOLA),
            text("sep-site.toml", site::F4B_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [a(
                "F4b-①",
                Assert::NotContains("public/index.html", "sep-analytics")
            )]
        )],
    },
    // F4c：合法 ID + 大小写 + respect_dnt + send_page_view。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F4c",
        name: "analytics-edge",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F4A_ZOLA),
            text("sep-site.toml", site::F4C_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F4c-①",
                    Assert::Contains("public/index.html", "data-respect-dnt=\"true\"")
                ),
                a(
                    "F4c-②",
                    Assert::Contains("public/index.html", "data-send-page-view=\"false\"")
                ),
                a(
                    "F4c-③",
                    Assert::Contains("public/index.html", "js/analytics.js")
                ),
                a(
                    "F4c-④",
                    Assert::NotContains("public/index.html", "rel=\"preconnect\"")
                ),
            ]
        )],
    },
    // F4d：CSP 与 GA 共存。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F4d",
        name: "analytics-csp",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F4D_ZOLA),
            text("sep-site.toml", site::F4D_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F4d-①",
                    Assert::Contains(
                        "public/index.html",
                        "script-src 'self' 'wasm-unsafe-eval' https://www.googletagmanager.com"
                    )
                ),
                a(
                    "F4d-②",
                    Assert::Contains(
                        "public/index.html",
                        "connect-src 'self' https://www.googletagmanager.com"
                    )
                ),
                a(
                    "F4d-③",
                    Assert::Contains(
                        "public/index.html",
                        "name=\"sep-analytics\" content=\"G-CSP123456\""
                    )
                ),
                a(
                    "F4d-④",
                    Assert::NotContains("public/index.html", "<script>")
                ),
            ]
        )],
    },
    // F5：组件属性白名单。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F5",
        name: "components",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F5_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/components.md", site::F5_COMPONENTS),
            bytes("static/pixel.png", site::PIXEL_PNG),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a("F5-①", Assert::FileExists("public/components/index.html")),
                a(
                    "F5-②",
                    Assert::Contains("public/components/index.html", "fetchpriority=\"high\"")
                ),
                a(
                    "F5-③",
                    Assert::NotContains("public/components/index.html", "onerror")
                ),
                a(
                    "F5-④",
                    Assert::NotContains("public/components/index.html", "onclick")
                ),
            ]
        )],
    },
    // F6：javascript: 图片地址——构建失败或产物干净，二选一。
    //
    // 判定串是 `src="javascript:` 而不是裸的 `javascript:`。原因（迁移时实测）：
    // `components/content.html:22` 对非 http(s) 的 src 走 `get_url(path=src)`，
    // Zola 把它拼成 `<base_url>/javascript:alert(1)` —— 产物里是
    // `src="https://example.com/javascript:alert(1)"`，**scheme 没有幸存**，只是
    // 子串里带着 "javascript:"。用裸串判定会永远红（且无法通过修主题来变绿，
    // 因为那不是 scheme 泄漏）。真正的判据是"scheme 有没有紧贴引号落到属性值开头"。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F6",
        name: "bad-image",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F6_ZOLA),
            text("content/_index.md", site::F6_HOME),
        ],
        phases: &[phase!(
            &[],
            true,
            [a(
                "F6-①",
                Assert::BuildFailsOrTreeClean("src=\"javascript:")
            )]
        )],
    },
    // F7：站点身份 URL scheme —— 只做契约校验，**不构建**。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F7",
        name: "bad-url",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F7_ZOLA),
            text("sep-site.toml", site::F7_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            false,
            [a("F7-①", Assert::SiteRejects("sep-site.toml"))]
        )],
    },
    // F8：功能开关（含页面级重开）。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F8",
        name: "switches",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F8_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/demo/_index.md", site::F8_SECTION),
            text("content/demo/page.md", site::F8_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F8-①",
                    Assert::NotContains("public/index.html", "js/math.js")
                ),
                a(
                    "F8-②",
                    Assert::NotContains("public/index.html", "js/copy-code.js")
                ),
                a(
                    "F8-③",
                    Assert::NotContains("public/index.html", "js/medium-zoom.min.js")
                ),
                a(
                    "F8-④",
                    Assert::NotContains("public/index.html", "js/search.js")
                ),
                a(
                    "F8-⑤",
                    Assert::NotContains("public/index.html", "sep-search")
                ),
                a(
                    "F8-⑥",
                    Assert::NotContains("public/index.html", "sep-search-btn")
                ),
                a(
                    "F8-⑦",
                    Assert::Contains("public/demo/page/index.html", "js/math.js")
                ),
            ]
        )],
    },
    // F9：界面文案配置层，不需要站点 i18n/ 文件。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F9",
        name: "i18n-extra",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F9_ZOLA),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [a(
                "F9-①",
                Assert::Contains("public/index.html", "跳到主要内容")
            )]
        )],
    },
    // F10：导航 href 的 scheme 白名单。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F10",
        name: "nav-scheme",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F10_ZOLA),
            text("sep-site.toml", site::F10_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F10-①",
                    Assert::NotContains("public/index.html", "javascript:alert")
                ),
                a("F10-②", Assert::Contains("public/index.html", ">正常<")),
            ]
        )],
    },
    // F11：父分区 [extra] 覆盖。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F11",
        name: "section-setting",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F11_ZOLA),
            text("content/_index.md", site::F11_HOME),
            text("content/part/_index.md", site::F11_SECTION),
            text("content/part/page.md", site::F11_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F11-①",
                    Assert::NotContains("public/part/page/index.html", "js/copy-code.js")
                ),
                a(
                    "F11-②",
                    Assert::Contains("public/index.html", "js/copy-code.js")
                ),
            ]
        )],
    },
    // F12：数据驱动侧栏。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F12",
        name: "sidebar-data",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F12_ZOLA),
            text("sidebar.json", site::F12_SIDEBAR),
            text("sidebar.en.json", site::F12_SIDEBAR_EN),
            text("content/_index.md", site::F12_HOME),
            text("content/demo/_index.md", site::F12_SECTION),
            text("content/demo/page.md", site::F12_PAGE),
            text("content/demo/page.en.md", site::F12_PAGE_EN),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F12-①",
                    Assert::Contains("public/demo/page/index.html", "数据目录")
                ),
                a(
                    "F12-②",
                    Assert::Contains("public/demo/page/index.html", "sep-nav-page is-active")
                ),
                a(
                    "F12-③",
                    Assert::Contains("public/demo/page/index.html", ">外部链接<")
                ),
                a(
                    "F12-④",
                    Assert::NotContains("public/demo/page/index.html", "script:alert")
                ),
                a(
                    "F12-⑤",
                    Assert::NotContains("public/demo/page/index.html", "data-sidebar-source")
                ),
                a(
                    "F12-⑥",
                    Assert::Contains("public/en/demo/page/index.html", "Example page")
                ),
            ]
        )],
    },
    // F13：控制字符走私 scheme。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F13",
        name: "control-scheme",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F13_ZOLA),
            text("sep-site.toml", site::F13_SITE),
            text("content/_index.md", site::HOME_ZH),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a("F13-①", Assert::SiteRejects("sep-site.toml")),
                a(
                    "F13-②",
                    Assert::NotContains("public/index.html", "script:alert")
                ),
                a("F13-③", Assert::Contains("public/index.html", ">正常<")),
            ]
        )],
    },
    // F15：主题默认值（T08 新增，补 ARCH §3.1 的覆盖空洞）。
    //
    // 为什么必须补：T08 之前，`base.html:99` 的 `fallback="true"`（math）与
    // `base.html:105` 的 `default(value=true)`（pagefind）写死在模板里，与 theme.toml
    // 文档声明的 `false` 相反；而**没有任何一条夹具钉住这两个默认值**——把 theme.toml
    // 的 math 改成 true，16 个 case 照样全绿（迁移 T06 时实测，等价性四步的第 3 步因此
    // 一度成了空转）。本 case 就是那条缺失的断言：
    // 站点完全不写 [extra.sep] 时，产物必须体现「math=false、pagefind=false」。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F15",
        name: "theme-defaults",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F15_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F2_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F15-①",
                    Assert::NotContains("public/index.html", "js/math.js")
                ),
                a("F15-②", Assert::Contains("public/js/math.js", "MathJax")),
                a(
                    "F15-③",
                    Assert::NotContains("public/index.html", "js/search.js")
                ),
                a(
                    "F15-④",
                    Assert::NotContains("public/index.html", "sep-search-btn")
                ),
            ]
        )],
    },
    // F16：sitemap 不收录 stub/noindex 页面（3.1 补遗；其余页面保持收录）。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F16",
        name: "sitemap",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F16_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/keep.md", site::F16_KEEP),
            text("content/stub.md", site::F16_STUB),
            text("content/noindex.md", site::F16_NOINDEX),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F16-①",
                    Assert::Contains("public/sitemap.xml", "https://example.com/keep/")
                ),
                a(
                    "F16-②",
                    Assert::NotContains("public/sitemap.xml", "https://example.com/stub/")
                ),
                a(
                    "F16-③",
                    Assert::NotContains("public/sitemap.xml", "https://example.com/noindex/")
                ),
                // 页面仍渲染、仍可被链接到达，只是 meta noindex 且不进 sitemap。
                a("F16-④", Assert::FileExists("public/stub/index.html")),
                a(
                    "F16-⑤",
                    Assert::Contains(
                        "public/stub/index.html",
                        "name=\"robots\" content=\"noindex, follow\""
                    )
                ),
                a(
                    "F16-⑥",
                    Assert::Contains(
                        "public/noindex/index.html",
                        "name=\"robots\" content=\"noindex, follow\""
                    )
                ),
            ]
        )],
    },
    // F14：JSON-LD 转义（`jsonld` 子命令）。
    CaseSpec {
        suite: Suite::Jsonld,
        id: "F14",
        name: "jsonld",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F14_ZOLA),
            text("content/demo/_index.md", site::F14_SECTION),
            text("content/demo/bad.md", site::F14_BAD),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a("F14-①", Assert::FileExists("public/demo/bad/index.html")),
                a(
                    "F14-②",
                    Assert::Contains("public/demo/bad/index.html", "application/ld+json")
                ),
                a(
                    "F14-③",
                    Assert::NotContains("public/demo/bad/index.html", "<script>alert(1)</script>")
                ),
                // 标题里的 < 必须以 JSON 转义形式出现，而不是裸的 </script>
                a(
                    "F14-④",
                    Assert::Contains("public/demo/bad/index.html", "\\u003c/script")
                ),
            ]
        )],
    },
    // F17：head 元数据与站点图标组（T-02 图标/主题色、T-03 generator/author/robots、
    // T-04 rel=license）。缺省不输出由既有演示站快照覆盖。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F17",
        name: "head-meta",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F17_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F17_PAGE),
            text("content/stub.md", site::F17_STUB),
            text("static/favicon.ico", "x"),
            text(
                "static/logo.svg",
                "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
            ),
            text("static/apple-touch-icon.png", "x"),
            text("static/site.webmanifest", "{}"),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F17-①",
                    Assert::Contains(
                        "public/page/index.html",
                        "name=\"generator\" content=\"Zola v"
                    )
                ),
                a(
                    "F17-②",
                    Assert::Contains(
                        "public/page/index.html",
                        "name=\"robots\" content=\"index, follow\""
                    )
                ),
                a(
                    "F17-③",
                    Assert::Contains(
                        "public/page/index.html",
                        "name=\"author\" content=\"Fixture Author\""
                    )
                ),
                a(
                    "F17-④",
                    Assert::Contains(
                        "public/page/index.html",
                        "rel=\"license\" href=\"https://creativecommons.org/licenses/by/4.0/\""
                    )
                ),
                a(
                    "F17-⑤",
                    Assert::Contains(
                        "public/page/index.html",
                        "rel=\"icon\" type=\"image/svg+xml\" href=\"https://example.com/logo.svg\""
                    )
                ),
                a(
                    "F17-⑥",
                    // 同一页只输出一个 rel=icon：icon_svg 优先，favicon 链接不得重复出现。
                    Assert::NotContains(
                        "public/page/index.html",
                        "rel=\"icon\" href=\"https://example.com/favicon.ico\""
                    )
                ),
                a(
                    "F17-⑦",
                    Assert::Contains(
                        "public/page/index.html",
                        "rel=\"apple-touch-icon\" href=\"https://example.com/apple-touch-icon.png\""
                    )
                ),
                a(
                    "F17-⑧",
                    Assert::Contains(
                        "public/page/index.html",
                        "rel=\"manifest\" href=\"https://example.com/site.webmanifest\""
                    )
                ),
                a(
                    "F17-⑨",
                    Assert::Contains(
                        "public/page/index.html",
                        "name=\"theme-color\" content=\"#ffffff\" media=\"(prefers-color-scheme: light)\""
                    )
                ),
                a(
                    "F17-⑩",
                    Assert::Contains(
                        "public/page/index.html",
                        "name=\"theme-color\" content=\"#18181b\" media=\"(prefers-color-scheme: dark)\""
                    )
                ),
                a(
                    "F17-⑪",
                    Assert::Contains(
                        "public/stub/index.html",
                        "name=\"robots\" content=\"noindex, follow\""
                    )
                ),
            ]
        )],
    },
    // F17B：只配 favicon、不配 icon_svg 时，favicon 链接必须出现且只出现一次。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F17B",
        name: "head-favicon-only",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F17B_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F17_PAGE),
            text("static/favicon.ico", "x"),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F17B-①",
                    Assert::Contains(
                        "public/page/index.html",
                        "rel=\"icon\" href=\"https://example.com/favicon.ico\""
                    )
                ),
                a(
                    "F17B-②",
                    Assert::NotContains("public/page/index.html", "type=\"image/svg+xml\" href=")
                ),
            ]
        )],
    },
    // F18：代码块官方属性 data-copy／data-name（T-05）。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F18",
        name: "code-attrs",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F18_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/code.md", site::F18_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F18-①",
                    Assert::Contains("public/code/index.html", "data-lang=\"rust\"")
                ),
                a(
                    "F18-②",
                    Assert::Contains("public/code/index.html", "data-copy=\"false\"")
                ),
                a(
                    "F18-③",
                    Assert::Contains("public/code/index.html", "data-name=\"mod.rs\"")
                ),
            ]
        )],
    },
    // F19：配置 fail-fast（T-14）。三个阶段各写错一个键，构建必须失败且 stderr 点名。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F19",
        name: "config-failfast",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F19_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F19_PAGE),
        ],
        phases: &[
            phase!(
                &[text("zola.toml", site::F19_ZOLA_PRESET)],
                true,
                [a("F19-①", Assert::BuildFailsWith("unknown preset"))]
            ),
            phase!(
                &[text("zola.toml", site::F19_ZOLA_OUTLINE)],
                true,
                [a("F19-②", Assert::BuildFailsWith("invalid outline"))]
            ),
            phase!(
                &[text("zola.toml", site::F19_ZOLA_CSP)],
                true,
                [a("F19-③", Assert::BuildFailsWith("csp_extra"))]
            ),
        ],
    },
    // F20：backlinks 与 reading_time（T-11／T-12）。预设 sep-cn 下 auto 开启；
    // 显式 false 关闭；backlinks_limit 截断并提示「其余 N 条略」。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F20",
        name: "backlinks-reading",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F20_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/alpha.md", site::F20_ALPHA),
            text("content/gamma.md", site::F20_GAMMA),
            text("content/beta.md", site::F20_BETA),
        ],
        phases: &[
            phase!(
                &[],
                true,
                [
                    a(
                        "F20-①",
                        Assert::Contains("public/beta/index.html", "class=\"sep-backlinks\"")
                    ),
                    a(
                        "F20-②",
                        Assert::Contains("public/beta/index.html", ">Alpha Page</a>")
                    ),
                    a(
                        "F20-③",
                        Assert::Contains("public/beta/index.html", ">Gamma Page</a>")
                    ),
                    a(
                        "F20-④",
                        Assert::NotContains("public/beta/index.html", "sep-backlinks-more")
                    ),
                    a(
                        "F20-⑤",
                        Assert::Contains("public/beta/index.html", "sep-entry-reading\">约 ")
                    ),
                    a(
                        "F20-⑥",
                        Assert::NotContains("public/alpha/index.html", "class=\"sep-backlinks\"")
                    ),
                    a(
                        "F20-⑫",
                        Assert::Contains(
                            "public/beta/index.html",
                            "sep-entry-reading\">约 1 分钟 · 4 字</p>"
                        )
                    ),
                    a(
                        "F20-⑬",
                        Assert::NotContains("public/beta/index.html", "$NUMBER")
                    ),
                ]
            ),
            phase!(
                &[text("zola.toml", site::F20_ZOLA_OFF)],
                true,
                [
                    a(
                        "F20-⑦",
                        Assert::NotContains("public/beta/index.html", "class=\"sep-backlinks\"")
                    ),
                    a(
                        "F20-⑧",
                        Assert::NotContains("public/beta/index.html", "sep-entry-reading")
                    ),
                ]
            ),
            phase!(
                &[text("zola.toml", site::F20_ZOLA_LIMIT)],
                true,
                [
                    a(
                        "F20-⑨",
                        Assert::Contains("public/beta/index.html", "其余 1 条略")
                    ),
                    a(
                        "F20-⑩",
                        Assert::Contains("public/beta/index.html", ">Alpha Page</a>")
                    ),
                    // 翻页器（doc-footer）也会出现 Gamma Page 的链接，所以判定串带上
                    // 被引用列表的 `<li>` 结构，只看「被引用」区块有没有被截掉。
                    a(
                        "F20-⑪",
                        Assert::NotContains(
                            "public/beta/index.html",
                            "<li><a href=\"https://example.com/gamma/\">Gamma Page</a></li>"
                        )
                    ),
                ]
            ),
            phase!(
                &[text("zola.toml", site::F20_ZOLA_OFFICIAL)],
                true,
                [
                    a(
                        "F20-⑭",
                        Assert::Contains("public/beta/index.html", "官方层 · 约 ")
                    ),
                    a(
                        "F20-⑮",
                        Assert::Contains("public/beta/index.html", "字（官方层）</p>")
                    ),
                    a(
                        "F20-⑯",
                        Assert::NotContains("public/beta/index.html", "L3层")
                    ),
                ]
            ),
            phase!(
                &[
                    text("zola.toml", site::F20_ZOLA_EN),
                    text("content/_index.en.md", site::F20_EN_HOME),
                    text("content/word.en.md", site::F20_EN_WORD),
                    text("content/thousand.en.md", site::F20_EN_THOUSAND),
                ],
                true,
                [
                    a(
                        "F20-⑰",
                        Assert::Contains(
                            "public/en/word/index.html",
                            "sep-entry-reading\">1 min read · 1 word</p>"
                        )
                    ),
                    a(
                        "F20-⑱",
                        Assert::NotContains("public/en/word/index.html", "1 words")
                    ),
                    a(
                        "F20-⑲",
                        Assert::Contains(
                            "public/en/thousand/index.html",
                            "sep-entry-reading\">5 min read · 1,000 words</p>"
                        )
                    ),
                    a(
                        "F20-⑳",
                        Assert::NotContains("public/en/thousand/index.html", "$PLURAL")
                    ),
                    a(
                        "F20-㉑",
                        Assert::NotContains("public/en/thousand/index.html", "$NUMBER")
                    ),
                ]
            ),
        ],
    },
    // F21：hidden 双读与 noindex（T-10）。三类页在 section 列表／sitemap／search 的差异。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F21",
        name: "hidden-noindex",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F21_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/sec/_index.md", site::F21_SECTION),
            text("content/sec/normal.md", site::F21_NORMAL),
            text("content/sec/native-hidden.md", site::F21_NATIVE_HIDDEN),
            text("content/sec/extra-hidden.md", site::F21_EXTRA_HIDDEN),
            text("content/sec/noindex.md", site::F21_NOINDEX),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F21-①",
                    Assert::FileExists("public/sec/native-hidden/index.html")
                ),
                a(
                    "F21-②",
                    Assert::FileExists("public/sec/extra-hidden/index.html")
                ),
                a(
                    "F21-③",
                    Assert::Contains("public/sec/index.html", "Normal Entry")
                ),
                a(
                    "F21-④",
                    Assert::NotContains("public/sec/index.html", "Native Hidden")
                ),
                a(
                    "F21-⑤",
                    Assert::NotContains("public/sec/index.html", "Extra Hidden")
                ),
                a(
                    "F21-⑥",
                    Assert::Contains("public/sec/index.html", "Noindex Entry")
                ),
                a(
                    "F21-⑦",
                    Assert::Contains("public/sitemap.xml", "https://example.com/sec/normal/")
                ),
                a(
                    "F21-⑧",
                    Assert::NotContains(
                        "public/sitemap.xml",
                        "https://example.com/sec/native-hidden/"
                    )
                ),
                a(
                    "F21-⑨",
                    Assert::NotContains(
                        "public/sitemap.xml",
                        "https://example.com/sec/extra-hidden/"
                    )
                ),
                a(
                    "F21-⑩",
                    Assert::NotContains("public/sitemap.xml", "https://example.com/sec/noindex/")
                ),
                a(
                    "F21-⑪",
                    Assert::Contains("public/sec/normal/index.html", "data-pagefind-body")
                ),
                a(
                    "F21-⑫",
                    Assert::NotContains(
                        "public/sec/native-hidden/index.html",
                        "data-pagefind-body"
                    )
                ),
                a(
                    "F21-⑬",
                    Assert::NotContains("public/sec/extra-hidden/index.html", "data-pagefind-body")
                ),
                a(
                    "F21-⑭",
                    Assert::NotContains("public/sec/noindex/index.html", "data-pagefind-body")
                ),
                a(
                    "F21-⑮",
                    Assert::Contains(
                        "public/sec/native-hidden/index.html",
                        "name=\"robots\" content=\"noindex, follow\""
                    )
                ),
                a(
                    "F21-⑯",
                    Assert::Contains(
                        "public/sec/extra-hidden/index.html",
                        "name=\"robots\" content=\"noindex, follow\""
                    )
                ),
                a(
                    "F21-⑰",
                    Assert::Contains(
                        "public/sec/normal/index.html",
                        "name=\"robots\" content=\"index, follow\""
                    )
                ),
            ]
        )],
    },
    // F22：Atom/RSS feed 与 head 自动发现（T-13）。feed_limit=2、卷分区 feed、include_in_feeds。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F22",
        name: "feeds",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F22_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/vol/_index.md", site::F22_SECTION),
            text("content/vol/old.md", site::F22_OLD),
            text("content/vol/mid.md", site::F22_MID),
            text("content/vol/new.md", site::F22_NEW),
            text("content/vol/skip.md", site::F22_SKIP),
            text("content/vol/nodate.md", site::F22_NODATE),
        ],
        phases: &[
            phase!(
                &[],
                true,
                [
                    a("F22-①", Assert::FileExists("public/atom.xml")),
                    a("F22-②", Assert::FileExists("public/vol/atom.xml")),
                    a(
                        "F22-③",
                        Assert::Contains("public/vol/atom.xml", "<title>New Entry</title>")
                    ),
                    a(
                        "F22-④",
                        Assert::Contains("public/vol/atom.xml", "<title>Mid Entry</title>")
                    ),
                    a(
                        "F22-⑤",
                        Assert::NotContains("public/vol/atom.xml", "<title>Old Entry</title>")
                    ),
                    a(
                        "F22-⑥",
                        Assert::NotContains("public/vol/atom.xml", "Skipped Entry")
                    ),
                    a(
                        "F22-⑦",
                        Assert::NotContains("public/vol/atom.xml", "No Date Entry")
                    ),
                    a(
                        "F22-⑧",
                        Assert::Contains("public/atom.xml", "https://example.com/vol/new/")
                    ),
                    a(
                        "F22-⑨",
                        Assert::Contains(
                            "public/vol/index.html",
                            "rel=\"alternate\" type=\"application/atom+xml\" title=\"Feed Fixture - 卷一\" href=\"https://example.com/vol/atom.xml\""
                        )
                    ),
                    a(
                        "F22-⑩",
                        Assert::Contains(
                            "public/vol/new/index.html",
                            "rel=\"alternate\" type=\"application/atom+xml\" title=\"Feed Fixture - 卷一\" href=\"https://example.com/vol/atom.xml\""
                        )
                    ),
                    a(
                        "F22-⑪",
                        Assert::Contains(
                            "public/index.html",
                            "rel=\"alternate\" type=\"application/atom+xml\" title=\"Feed Fixture\" href=\"https://example.com/atom.xml\""
                        )
                    ),
                    a(
                        "F22-⑫",
                        Assert::Contains(
                            "public/vol/atom.xml",
                            "<author><name>Fixture Author</name></author>"
                        )
                    ),
                    a("F22-⑬", Assert::FileExists("public/rss.xml")),
                    a("F22-⑭", Assert::FileExists("public/vol/rss.xml")),
                    a(
                        "F22-⑮",
                        Assert::Contains("public/vol/rss.xml", "<title>New Entry</title>")
                    ),
                    a(
                        "F22-⑯",
                        Assert::NotContains("public/vol/rss.xml", "<title>Old Entry</title>")
                    ),
                    a(
                        "F22-⑰",
                        Assert::Contains(
                            "public/vol/rss.xml",
                            "<dc:creator>Fixture Author</dc:creator>"
                        )
                    ),
                    a(
                        "F22-⑱",
                        Assert::Contains(
                            "public/vol/rss.xml",
                            "<link>https://example.com/vol/new/</link>"
                        )
                    ),
                    a(
                        "F22-⑲",
                        Assert::Contains(
                            "public/vol/index.html",
                            "rel=\"alternate\" type=\"application/rss+xml\" title=\"Feed Fixture - 卷一\" href=\"https://example.com/vol/rss.xml\""
                        )
                    ),
                    a(
                        "F22-⑳",
                        Assert::Contains(
                            "public/index.html",
                            "rel=\"alternate\" type=\"application/rss+xml\" title=\"Feed Fixture\" href=\"https://example.com/rss.xml\""
                        )
                    ),
                    // 无 description 站点：RSS 2.0 仍必须有 channel <description>（回退 title）。
                    a(
                        "F22-㉑",
                        Assert::Contains(
                            "public/vol/rss.xml",
                            "<description>Feed Fixture</description>"
                        )
                    ),
                    a(
                        "F22-㉒",
                        Assert::Contains("public/vol/rss.xml", "<title>Mid Entry</title>")
                    ),
                    a(
                        "F22-㉓",
                        Assert::Contains("public/vol/rss.xml", "<language>zh</language>")
                    ),
                    a(
                        "F22-㉔",
                        Assert::Contains(
                            "public/vol/rss.xml",
                            "<guid isPermaLink=\"true\">https://example.com/vol/new/</guid>"
                        )
                    ),
                    a(
                        "F22-㉕",
                        Assert::Contains(
                            "public/vol/rss.xml",
                            "<atom:link rel=\"self\" type=\"application/rss+xml\" href=\"https://example.com/vol/rss.xml\"/>"
                        )
                    ),
                    a(
                        "F22-㉖",
                        Assert::NotContains("public/vol/rss.xml", "Skipped Entry")
                    ),
                    a(
                        "F22-㉗",
                        Assert::NotContains("public/vol/rss.xml", "No Date Entry")
                    ),
                    a(
                        "F22-㉘",
                        Assert::Contains(
                            "public/vol/new/index.html",
                            "rel=\"alternate\" type=\"application/rss+xml\" title=\"Feed Fixture - 卷一\" href=\"https://example.com/vol/rss.xml\""
                        )
                    ),
                ]
            ),
            phase!(
                &[text("zola.toml", site::F22_ZOLA_EMPTY)],
                true,
                [
                    a(
                        "F22-㉙",
                        Assert::NotContains("public/index.html", "type=\"application/atom+xml\"")
                    ),
                    a(
                        "F22-㉚",
                        Assert::NotContains(
                            "public/vol/index.html",
                            "type=\"application/rss+xml\""
                        )
                    ),
                ]
            ),
        ],
    },
    // F23：作者单页 /authors/（T-15）。A–Z 锚点齐全、作者/中文名/词条链接、空数据兜底。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F23",
        name: "authors",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F15_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/authors.md", site::F23_AUTHORS_MD),
            text("content/authors.json", site::F23_AUTHORS_JSON),
        ],
        phases: &[
            phase!(
                &[],
                true,
                [
                    a("F23-①", Assert::FileExists("public/authors/index.html")),
                    a(
                        "F23-②",
                        Assert::Contains("public/authors/index.html", "id=\"letter-A\"")
                    ),
                    a(
                        "F23-③",
                        Assert::Contains("public/authors/index.html", "id=\"letter-Z\"")
                    ),
                    a(
                        "F23-④",
                        Assert::Contains("public/authors/index.html", "href=\"#letter-Z\"")
                    ),
                    a(
                        "F23-⑤",
                        Assert::Contains("public/authors/index.html", "Corey Dyck")
                    ),
                    a(
                        "F23-⑥",
                        Assert::Contains("public/authors/index.html", "科里·戴克")
                    ),
                    a(
                        "F23-⑦",
                        Assert::Contains(
                            "public/authors/index.html",
                            "href=\"https://example.com/1/entry-one/\""
                        )
                    ),
                    a(
                        "F23-⑧",
                        Assert::Contains("public/authors/index.html", "共 2 位作者 · 3 个条目")
                    ),
                    a(
                        "F23-⑨",
                        Assert::Contains("public/authors/index.html", "词条二")
                    ),
                    a(
                        "F23-⑩",
                        Assert::NotContains("public/authors/index.html", "sep-authors-empty")
                    ),
                    // 作者页按登记表口径走宽版布局：body 带 layout-wide，无侧栏/右栏类。
                    a(
                        "F23-⑪",
                        Assert::Contains(
                            "public/authors/index.html",
                            "class=\"sep-body layout-wide\""
                        )
                    ),
                ]
            ),
            phase!(
                &[text("content/authors.json", "{}")],
                true,
                [
                    a(
                        "F23-⑫",
                        Assert::Contains("public/authors/index.html", "暂无作者数据。")
                    ),
                    a(
                        "F23-⑬",
                        Assert::NotContains("public/authors/index.html", "id=\"letter-A\"")
                    ),
                ]
            ),
        ],
    },
    // F24：CSP 分档（T-16）。math=false 时 style-src 仅 'self'；math=true 保留
    // 'unsafe-inline'；提示块标题改静态 :lang() CSS（中文覆盖、英文默认兜底）。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F24",
        name: "csp-math",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F24_ZOLA_MATH_OFF),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F24_PAGE),
        ],
        phases: &[
            phase!(
                &[],
                true,
                [
                    a(
                        "F24-①",
                        Assert::Contains("public/page/index.html", "style-src 'self'; img-src")
                    ),
                    a(
                        "F24-②",
                        Assert::NotContains("public/page/index.html", "unsafe-inline")
                    ),
                    a(
                        "F24-③",
                        Assert::NotContains("public/page/index.html", "<style")
                    ),
                    a(
                        "F24-④",
                        Assert::Contains("public/page/index.html", "markdown-alert-note")
                    ),
                    a(
                        "F24-⑤",
                        Assert::Contains("public/css/components.css", "content:\"Note\"")
                    ),
                    a(
                        "F24-⑥",
                        Assert::Contains("public/css/components.css", "content:\"注意\"")
                    ),
                ]
            ),
            phase!(
                &[text("zola.toml", site::F24_ZOLA_MATH_ON)],
                true,
                [a(
                    "F24-⑦",
                    Assert::Contains(
                        "public/page/index.html",
                        "style-src 'self' 'unsafe-inline'; img-src"
                    )
                )]
            ),
            phase!(
                &[text("zola.toml", site::F24_ZOLA_CSP_OFF)],
                true,
                [a(
                    "F24-⑧",
                    Assert::NotContains("public/page/index.html", "Content-Security-Policy")
                )]
            ),
        ],
    },
    // F25：404 搜索入口（T-20）。pagefind 开：404 输出搜索按钮、弹窗与 search.js，
    // 并补 meta sep-base（search.js 靠它定位 Pagefind 索引）；关：一律不输出。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F25",
        name: "404-search",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F25_ZOLA_PAGEFIND_ON),
            text("content/_index.md", site::F25_HOME),
        ],
        phases: &[
            phase!(
                &[],
                true,
                [
                    a(
                        "F25-①",
                        Assert::Contains("public/404.html", "data-search-open")
                    ),
                    a(
                        "F25-②",
                        Assert::Contains("public/404.html", "id=\"sep-search\"")
                    ),
                    a("F25-③", Assert::Contains("public/404.html", "js/search.js")),
                    a(
                        "F25-④",
                        Assert::Contains("public/404.html", "name=\"sep-base\"")
                    ),
                    a(
                        "F25-⑤",
                        Assert::Contains("public/404.html", "sep-404-search-btn")
                    ),
                ]
            ),
            phase!(
                &[text("zola.toml", site::F25_ZOLA_PAGEFIND_OFF)],
                true,
                [
                    a(
                        "F25-⑥",
                        Assert::NotContains("public/404.html", "data-search-open")
                    ),
                    a(
                        "F25-⑦",
                        Assert::NotContains("public/404.html", "js/search.js")
                    ),
                ]
            ),
        ],
    },
    // F26：响应式图片（T-22）。传 widths 的位图出 <picture>＋srcset＋WebP；
    // 不传 widths 的位图仍是单图（默认关闭，3.1 行为不变）；传 widths 的 SVG
    // 必须回落单图——`resize_image` 对 SVG 会硬失败，构建能过本身就是断言。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F26",
        name: "responsive-image",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F26_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F26_PAGE),
            site::f26_assets()[0],
            site::f26_assets()[1],
        ],
        phases: &[phase!(
            &[],
            true,
            [
                a(
                    "F26-①",
                    Assert::Contains("public/page/index.html", "<picture")
                ),
                a(
                    "F26-②",
                    Assert::Contains("public/page/index.html", "srcset=")
                ),
                a(
                    "F26-③",
                    Assert::Contains("public/page/index.html", "image/webp")
                ),
                a("F26-④", Assert::Contains("public/page/index.html", " 16w")),
                a("F26-⑤", Assert::Contains("public/page/index.html", " 32w")),
                // SVG 走单图分支：不能出现它为源的 processed 路径。
                a(
                    "F26-⑥",
                    Assert::Contains("public/page/index.html", "pic.svg")
                ),
                a(
                    "F26-⑦",
                    Assert::NotContains("public/page/index.html", "alt=\"矢量图\" srcset")
                ),
                // 默认关闭：不传 widths 的那张仍是裸 <img>（没有 srcset）。
                a(
                    "F26-⑧",
                    Assert::Contains("public/page/index.html", "alt=\"单图\" width")
                ),
            ]
        )],
    },
    // F27：正文组件的 markdown-safe 约束（T-30）。组件输出先于 markdown 渲染，
    // 若输出含空行或 4 空格缩进，CommonMark 会把它当缩进代码块。这里用五种调用形态
    // （多行参数、行首缩进、顶格多行、列表内 4 空格缩进、行内）一次覆盖。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F27",
        name: "markdown-safe",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F27_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F27_PAGE),
            site::f27_assets()[0],
        ],
        phases: &[phase!(
            &[],
            true,
            [
                // ① 组件确实渲染成 HTML（构建能过、页里出现 figcaption）。
                a(
                    "F27-①",
                    Assert::Contains(
                        "public/page/index.html",
                        "<figcaption>多行 caption</figcaption>"
                    )
                ),
                // ② 多行参数调用不得退化成代码块。
                a(
                    "F27-②",
                    Assert::NotContains("public/page/index.html", "<pre><code>&lt;figure")
                ),
                // ③ 行首缩进调用不得退化成代码块。
                a(
                    "F27-③",
                    Assert::NotContains(
                        "public/page/index.html",
                        "<pre><code>&lt;span class=&quot;sep-badge"
                    )
                ),
                // ④ 列表内 4 空格缩进的 figure 仍留在 <li> 里，且未被包进 <pre>。
                a(
                    "F27-④",
                    Assert::Contains(
                        "public/page/index.html",
                        "<figcaption>列表内 caption</figcaption>"
                    )
                ),
                // ⑤ 列表内多尺寸图仍出 <picture>（不是被当代码块转义）。
                a(
                    "F27-⑤",
                    Assert::Contains("public/page/index.html", "<picture class=\"sep-picture\">")
                ),
                // ⑥ 列表内的图必须在 <li> 内：`</figure>` 出现在 `</li>` 之前。
                a(
                    "F27-⑥",
                    Assert::Contains(
                        "public/page/index.html",
                        "列表内 caption</figcaption></figure>\n"
                    )
                ),
                // ⑦ 行内徽标保持行内：`<span class=\"sep-badge tip\">行内</span>` 与前后文字同段。
                a(
                    "F27-⑦",
                    Assert::Contains(
                        "public/page/index.html",
                        "行内 <span class=\"sep-badge tip\">行内</span> 之后还有文字"
                    )
                ),
                // ⑧ 全页不得出现把组件输出当代码块的痕迹（任何一种缩进都没触发）。
                a(
                    "F27-⑧",
                    Assert::NotContains(
                        "public/page/index.html",
                        "<pre><code>&lt;img class=&quot;sep-image"
                    )
                ),
            ]
        )],
    },
    // F28：行号与高亮行（T-36／R-19）。Zola 0.23.6 的 giallo **已原生输出**行号与高亮
    // 类名，主题只补样式（user-select:none、右侧 hairline、颜色取 tokens）。这里断言
    // 输出结构，防的是"某天升级 Zola／改 giallo 主题后行号悄悄消失而没人发现"。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F28",
        name: "linenos",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F28_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F28_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                // ① 行号 span 存在。
                a(
                    "F28-①",
                    Assert::Contains("public/page/index.html", "class=\"giallo-ln\"")
                ),
                // ② 行号带 aria-hidden（读屏不念）。
                a(
                    "F28-②",
                    Assert::Contains(
                        "public/page/index.html",
                        "aria-hidden=\"true\" class=\"giallo-ln\""
                    )
                ),
                // ③ `linenostart=98` 生效：出现补空格后的 " 98"。
                a(
                    "F28-③",
                    Assert::Contains("public/page/index.html", "class=\"giallo-ln\"> 98</span>")
                ),
                // ④ 高位行号不被空格补齐截断：出现 "100"。
                a(
                    "F28-④",
                    Assert::Contains("public/page/index.html", "class=\"giallo-ln\">100</span>")
                ),
                // ⑤ `hl_lines=3` 生效：高亮类名挂在整行 span 上。
                a(
                    "F28-⑤",
                    Assert::Contains("public/page/index.html", "class=\"giallo-l z-l-hl z-d-hl\"")
                ),
                // ⑥ 无 `linenos` 的块**不带**行号（对照组）。
                a(
                    "F28-⑥",
                    Assert::NotContains(
                        "public/page/index.html",
                        "class=\"giallo-ln\">1</span><span>fn</span><span> plain"
                    )
                ),
            ]
        )],
    },
    // F29：宽版布局 layout = "wide"（2026-12-29）。页面有二级标题且主题默认开侧栏、右栏，
    // 但 wide 必须把它们一并关掉：body 只有 sep-body layout-wide 两个类，
    // 侧栏与大纲（含窄屏本地导航的本页目录）都不输出，CSS 再把正文列拉到与首页同宽 80vw。
    CaseSpec {
        suite: Suite::Fixtures,
        id: "F29",
        name: "layout-wide",
        theme_name: "zola-sep",
        setup: &[
            text("zola.toml", site::F15_ZOLA),
            text("content/_index.md", site::HOME_ZH),
            text("content/page.md", site::F29_PAGE),
        ],
        phases: &[phase!(
            &[],
            true,
            [
                // ① body 精确带 layout-wide，且不再带 has-sidebar／has-aside。
                a(
                    "F29-①",
                    Assert::Contains("public/page/index.html", "class=\"sep-body layout-wide\"")
                ),
                // ② 左侧栏不输出。
                a(
                    "F29-②",
                    Assert::NotContains("public/page/index.html", "sep-sidebar")
                ),
                // ③ 右栏页内大纲不输出（页面确有 `## 小节` 可生成大纲）。
                a(
                    "F29-③",
                    Assert::NotContains("public/page/index.html", "sep-toc")
                ),
                // ④ 窄屏本地导航也不出现「本页目录」下拉（has_outline 必须随 wide 关闭）。
                a(
                    "F29-④",
                    Assert::NotContains("public/page/index.html", "sep-outline")
                ),
            ]
        )],
    },
];

/// 某子命令下的全部用例。
#[must_use]
pub fn cases_of(suite: Suite) -> Vec<&'static CaseSpec> {
    CASES.iter().filter(|case| case.suite == suite).collect()
}

/// 某子命令的断言总数。
#[must_use]
pub fn assertion_total(suite: Suite) -> usize {
    cases_of(suite)
        .iter()
        .map(|case| case.assertion_count())
        .sum()
}

// ── 运行器 ───────────────────────────────────────────────────────────────────────

/// 运行一个阶段的结果。
#[derive(Debug, Clone, Default)]
pub struct PhaseOutcome {
    /// `zola build` 是否失败。
    pub build_failed: bool,
    /// 诊断。
    pub findings: Vec<Finding>,
}

/// 一个用例的运行结果。
#[derive(Debug, Clone)]
pub struct CaseOutcome {
    /// 用例编号。
    pub id: &'static str,
    /// 用例名。
    pub name: &'static str,
    /// 诊断。
    pub findings: Vec<Finding>,
}

impl CaseOutcome {
    /// 是否通过。
    #[must_use]
    pub fn passed(&self) -> bool {
        !self
            .findings
            .iter()
            .any(|finding| finding.level == Level::Error)
    }
}

/// 把 `templates/`、`static/`（除 `static/mathjax`）、`theme.toml` 复制到 `<tmp>/_theme`。
///
/// 只做一次：后续每个 case 用硬链接树从这里"复制"主题，避免 16 × 23 MB 的复制。
///
/// # Errors
///
/// 复制主题文件或写 `MathJax` 桩失败时返回 IO 错误。
pub fn materialize_theme(root: &Path, tmp: &Path) -> Result<PathBuf, crate::Error> {
    let target = tmp.join("_theme");
    copy_tree(&root.join("templates"), &target.join("templates"), &[])?;
    copy_tree(&root.join("sass"), &target.join("sass"), &[])?;
    // MathJax 17 MB 且夹具从不断言它的内容；只留 head.html:37 需要的那个入口文件。
    copy_tree(&root.join("static"), &target.join("static"), &["mathjax"])?;
    let stub = target.join("static").join("mathjax").join("tex-svg.js");
    if let Some(parent) = stub.parent() {
        std::fs::create_dir_all(parent).map_err(|error| crate::Error::io(parent, error))?;
    }
    std::fs::write(&stub, b"").map_err(|error| crate::Error::io(&stub, error))?;
    let theme_toml = root.join("theme.toml");
    std::fs::copy(&theme_toml, target.join("theme.toml"))
        .map_err(|error| crate::Error::io(&theme_toml, error))?;
    Ok(target)
}

/// 建一个 case 的站点目录：硬链接树铺主题 + 写 setup 文件。
///
/// # Errors
///
/// 建目录、链接主题或写 setup 文件失败时返回 IO 错误。
pub fn provision_site(tmp: &Path, theme: &Path, case: &CaseSpec) -> Result<PathBuf, crate::Error> {
    let site = tmp.join(case.name);
    let theme_dir = site.join("themes").join(case.theme_name);
    link_tree(theme, &theme_dir)?;
    std::fs::create_dir_all(site.join("content"))
        .map_err(|error| crate::Error::io(&site, error))?;
    write_all(&site, case.setup)?;
    Ok(site)
}

/// 施加一个阶段的写入。
///
/// # Errors
///
/// 写阶段文件失败时返回 IO 错误。
pub fn apply_phase(site: &Path, phase: &Phase) -> Result<(), crate::Error> {
    write_all(site, phase.writes)
}

/// 评估一个阶段的断言（不带构建输出）。
///
/// `build_failed` 由调用方传入：只有 `Assert::BuildFailsOrTreeClean` 与
/// `Assert::BuildFailsWith` 会用到它；后者需要 stderr，请用 [`evaluate_with_output`]。
#[must_use]
pub fn evaluate(site: &Path, phase: &Phase, build_failed: bool) -> PhaseOutcome {
    evaluate_with_output(site, phase, build_failed, "")
}

/// 评估一个阶段的断言，并带上构建失败时的 stderr（供 `Assert::BuildFailsWith` 核对消息）。
#[must_use]
pub fn evaluate_with_output(
    site: &Path,
    phase: &Phase,
    build_failed: bool,
    build_stderr: &str,
) -> PhaseOutcome {
    let mut outcome = PhaseOutcome {
        build_failed,
        findings: Vec::new(),
    };
    for assertion in phase.assertions {
        if let Some(message) =
            check_assertion_with_output(site, assertion, build_failed, build_stderr)
        {
            outcome.findings.push(Finding::error(
                format!("fixtures/{}", assertion.code),
                format!("{}：{message}", assertion.code),
            ));
        }
    }
    outcome
}

/// 单条断言的判定（不带构建输出）；通过返回 `None`，失败返回人读原因。
#[must_use]
pub fn check_assertion(site: &Path, assertion: &Assertion, build_failed: bool) -> Option<String> {
    check_assertion_with_output(site, assertion, build_failed, "")
}

/// 单条断言的判定，带构建 stderr；通过返回 `None`，失败返回人读原因。
#[must_use]
pub fn check_assertion_with_output(
    site: &Path,
    assertion: &Assertion,
    build_failed: bool,
    build_stderr: &str,
) -> Option<String> {
    match assertion.check {
        Assert::FileExists(rel) => {
            let path = site.join(rel);
            if path.is_file() {
                None
            } else {
                Some(format!("缺少产物 {rel}"))
            }
        }
        Assert::FilesExist(rels) => {
            let missing: Vec<&str> = rels
                .iter()
                .copied()
                .filter(|rel| !site.join(rel).is_file())
                .collect();
            if missing.is_empty() {
                None
            } else {
                Some(format!("缺少产物 {}", missing.join(", ")))
            }
        }
        Assert::Contains(rel, needle) => match read(site, rel) {
            None => Some(format!("无法读取 {rel}")),
            Some(text) if text.contains(needle) => None,
            Some(_) => Some(format!("{rel} 应包含 {needle:?}")),
        },
        Assert::NotContains(rel, needle) => match read(site, rel) {
            None => Some(format!("无法读取 {rel}")),
            Some(text) if text.contains(needle) => Some(format!("{rel} 不应包含 {needle:?}")),
            Some(_) => None,
        },
        Assert::TreeNotContains(needle) => tree_hit(&site.join("public"), needle)
            .map(|hit| format!("产物里出现了 {needle:?}：{hit}")),
        Assert::SiteRejects(rel) => {
            let path = site.join(rel);
            match crate::site::check_file(&path) {
                // 读不到 / 解析失败 / 有 error 结论，三种都算"拒绝"。
                Err(_) => None,
                Ok(report) if report.has_errors() => None,
                Ok(_) => Some(format!("check-site 未拒绝 {rel}")),
            }
        }
        Assert::BuildFailsOrTreeClean(needle) => {
            if build_failed {
                return None;
            }
            tree_hit(&site.join("public"), needle)
                .map(|hit| format!("构建未失败，且产物里出现了 {needle:?}：{hit}"))
        }
        Assert::BuildFailsWith(needle) => {
            if !build_failed {
                Some(format!(
                    "构建应当失败（期望 stderr 含 {needle:?}），实际成功"
                ))
            } else if build_stderr.contains(needle) {
                None
            } else {
                Some(format!(
                    "构建失败但 stderr 不含 {needle:?}（stderr 末尾：{}）",
                    build_stderr
                        .lines()
                        .rev()
                        .take(3)
                        .collect::<Vec<_>>()
                        .join(" / ")
                ))
            }
        }
    }
}

/// 读站点内文件（UTF-8 有损）。
fn read(site: &Path, rel: &str) -> Option<String> {
    std::fs::read(site.join(rel))
        .ok()
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
}

/// 在目录树里找第一个包含 `needle` 的文件。
fn tree_hit(dir: &Path, needle: &str) -> Option<String> {
    if !dir.is_dir() {
        return None;
    }
    for entry in WalkDir::new(dir).sort_by_file_name() {
        let Ok(entry) = entry else {
            continue;
        };
        if !entry.file_type().is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(entry.path()) else {
            continue;
        };
        if String::from_utf8_lossy(&bytes).contains(needle) {
            return Some(entry.path().display().to_string());
        }
    }
    None
}

/// 按顺序写一批文件（父目录自动建）。
fn write_all(site: &Path, writes: &[Write]) -> Result<(), crate::Error> {
    for write in writes {
        let path = site.join(write.path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|error| crate::Error::io(parent, error))?;
        }
        match write.body {
            Body::Text(body) => {
                std::fs::write(&path, body.as_bytes())
                    .map_err(|error| crate::Error::io(&path, error))?;
            }
            Body::Bytes(body) => {
                std::fs::write(&path, body).map_err(|error| crate::Error::io(&path, error))?;
            }
        }
    }
    Ok(())
}

/// 复制一棵目录树；`exclude` 是不进入的**一级子目录**名。
fn copy_tree(src: &Path, dst: &Path, exclude: &[&str]) -> Result<(), crate::Error> {
    for entry in WalkDir::new(src).sort_by_file_name() {
        let entry = entry.map_err(|error| crate::Error::Other(format!("遍历失败：{error}")))?;
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        if let Some(first) = rel.components().next() {
            let name = first.as_os_str().to_string_lossy();
            if exclude.contains(&name.as_ref()) {
                continue;
            }
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target).map_err(|error| crate::Error::io(&target, error))?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent).map_err(|error| crate::Error::io(parent, error))?;
            }
            std::fs::copy(entry.path(), &target)
                .map_err(|error| crate::Error::io(&target, error))?;
        }
    }
    Ok(())
}

/// 用硬链接树复制（跨卷或权限不足时回退为整份复制）。
///
/// 为什么硬链接：主题目录 6.2 MB × 18 个 case，复制要几百毫秒到几秒；
/// 硬链接后每个文件只多一个目录项。
fn link_tree(src: &Path, dst: &Path) -> Result<(), crate::Error> {
    for entry in WalkDir::new(src).sort_by_file_name() {
        let entry = entry.map_err(|error| crate::Error::Other(format!("遍历失败：{error}")))?;
        let rel = entry.path().strip_prefix(src).unwrap_or(entry.path());
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target).map_err(|error| crate::Error::io(&target, error))?;
            continue;
        }
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).map_err(|error| crate::Error::io(parent, error))?;
        }
        if std::fs::hard_link(entry.path(), &target).is_err() {
            // 硬链接失败（跨卷、FAT、权限）→ 回退复制。不打印 warn：
            // 这是正常的降级路径，打印会让夹具输出变吵。
            std::fs::copy(entry.path(), &target)
                .map_err(|error| crate::Error::io(&target, error))?;
        }
    }
    Ok(())
}

/// 创建一个受管理的临时目录。
///
/// # Errors
///
/// 创建临时目录失败时返回错误。
pub fn scratch_dir() -> Result<TempDir, crate::Error> {
    tempfile::Builder::new()
        .prefix("sepctl-fixtures-")
        .tempdir()
        .map_err(|error| crate::Error::Other(format!("无法创建临时目录：{error}")))
}

// ── 用例表自检 ───────────────────────────────────────────────────────────────────

/// 断言用例表与 ARCH §3.1 的期望一致。
///
/// 这条自检是"清单先于实现"的守卫：谁把 `CASES` 改错（少一条断言、多一个 case），
/// 单测会直接红，而不是等到验收时才发现数字对不上。
///
/// 与 ARCH §3.1 的 16 case / 49 断言相比，T08 按 `TASKS.md` T08 的验收要求补了
/// **F15「主题默认值」**（+1 case / +4 断言 / +1 build）。理由是原清单里没有任何
/// 一条断言钉住 `math` / `pagefind` 的默认值——把 theme.toml 的 math 改成 true，
/// 16 个 case 照样全绿，等于这两个默认值没有门禁。
/// 3.1 补遗再加 **F16「sitemap 过滤」**（+1 case / +6 断言 / +1 build）：noindex/
/// stub 页面必须从 sitemap 排除，同时仍渲染并带 `noindex, follow`。
/// 086 任务（W1/W2）加 **F17「head 元数据」**（11 断言）与 **F18「代码块属性」**（3 断言）；
/// W3 加 **F19「配置 fail-fast」**（3 阶段 / 3 断言 / 3 build）、**F20「backlinks 与
/// `reading_time`」**（5 阶段 / 21 断言 / 5 build）、**F21「hidden 双读与 noindex」**
/// （17 断言 / 1 build）、**F22「Atom/RSS feed 与自动发现」**（2 阶段 / 30 断言 / 2 build）、
/// **F23「作者单页」**（2 阶段 / 13 断言 / 2 build）；W4 加 **F24「CSP 分档」**
/// （3 阶段 / 8 断言 / 3 build）；W5 加 **F25「404 搜索入口」**（2 阶段 / 7 断言 / 2 build）、
/// **F26「响应式图片」**（8 断言 / 1 build）；T-30 加 **F27「正文组件 markdown-safe」**
/// （8 断言 / 1 build）；T-36 加 **F28「行号与高亮行」**（6 断言 / 1 build）；
/// 2026-12-29 加 **F29「宽版布局」**（4 断言 / 1 build）。
pub const FIXTURES_CASE_COUNT: usize = 32;
/// ARCH §3.1：`fixtures` 断言合计。
pub const FIXTURES_ASSERTION_COUNT: usize = 200;
/// ARCH §3.1：`jsonld` use case 数。
pub const JSONLD_CASE_COUNT: usize = 1;
/// ARCH §3.1：`jsonld` 断言数。
pub const JSONLD_ASSERTION_COUNT: usize = 4;
/// ARCH §3.1：合计 `zola build` 次数。
pub const TOTAL_BUILD_COUNT: usize = 43;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn case_counts_match_the_spec() {
        assert_eq!(cases_of(Suite::Fixtures).len(), FIXTURES_CASE_COUNT);
        assert_eq!(assertion_total(Suite::Fixtures), FIXTURES_ASSERTION_COUNT);
        assert_eq!(cases_of(Suite::Jsonld).len(), JSONLD_CASE_COUNT);
        assert_eq!(assertion_total(Suite::Jsonld), JSONLD_ASSERTION_COUNT);
        assert_eq!(
            CASES.iter().map(CaseSpec::build_count).sum::<usize>(),
            TOTAL_BUILD_COUNT
        );
    }

    #[test]
    fn case_ids_and_names_are_unique() {
        let mut ids: Vec<&str> = CASES.iter().map(|case| case.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), before, "case id 重复");

        let mut names: Vec<&str> = CASES.iter().map(|case| case.name).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(names.len(), before, "case name 重复");
    }

    #[test]
    fn assertion_codes_are_prefixed_by_their_case_id() {
        for case in CASES {
            for phase in case.phases {
                for assertion in phase.assertions {
                    assert!(
                        assertion.code.starts_with(case.id),
                        "{} 的断言编号 {} 与 case id 不匹配",
                        case.id,
                        assertion.code
                    );
                }
            }
        }
    }

    #[test]
    fn only_f7_skips_the_build() {
        let no_build: Vec<&str> = CASES
            .iter()
            .filter(|case| case.build_count() < case.phases.len())
            .map(|case| case.id)
            .collect();
        assert_eq!(no_build, vec!["F7"]);
    }

    #[test]
    fn materialize_and_provision_write_the_expected_layout() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let tmp = scratch_dir().expect("临时目录");
        let theme = materialize_theme(&root, tmp.path()).expect("铺主题");
        // 主题必须带 templates/ theme.toml 与 static/，且 mathjax 只剩桩。
        assert!(theme.join("templates/base.html").is_file());
        assert!(theme.join("theme.toml").is_file());
        assert!(theme.join("sass/css/tokens.scss").is_file());
        let mathjax = theme.join("static/mathjax");
        let count = std::fs::read_dir(&mathjax).expect("mathjax 目录").count();
        assert_eq!(
            count, 1,
            "mathjax 只应留一个 tex-svg.js 桩，实测 {count} 项"
        );
        assert!(mathjax.join("tex-svg.js").is_file());

        let case = cases_of(Suite::Fixtures)[0];
        let site = provision_site(tmp.path(), &theme, case).expect("铺站点");
        assert!(site.join("zola.toml").is_file());
        assert!(site.join("content/_index.md").is_file());
        assert!(
            site.join("themes")
                .join(case.theme_name)
                .join("theme.toml")
                .is_file()
        );
    }

    #[test]
    fn assertion_checkers_behave() {
        let tmp = scratch_dir().expect("临时目录");
        let site = tmp.path();
        std::fs::create_dir_all(site.join("public")).expect("建 public");
        std::fs::write(site.join("public/a.html"), "<p>hello</p>").expect("写");

        assert!(
            check_assertion(site, &a("X-①", Assert::FileExists("public/a.html")), false).is_none()
        );
        assert!(
            check_assertion(
                site,
                &a("X-②", Assert::FileExists("public/nope.html")),
                false
            )
            .is_some()
        );
        assert!(
            check_assertion(
                site,
                &a("X-③", Assert::Contains("public/a.html", "hello")),
                false
            )
            .is_none()
        );
        assert!(
            check_assertion(
                site,
                &a("X-④", Assert::NotContains("public/a.html", "bye")),
                false
            )
            .is_none()
        );
        assert!(
            check_assertion(
                site,
                &a("X-⑤", Assert::NotContains("public/a.html", "hello")),
                false
            )
            .is_some()
        );
        assert!(
            check_assertion(site, &a("X-⑥", Assert::TreeNotContains("hello")), false).is_some()
        );
        assert!(check_assertion(site, &a("X-⑦", Assert::TreeNotContains("bye")), false).is_none());
        // F6 的二选一：构建失败时无条件通过。
        assert!(
            check_assertion(
                site,
                &a("X-⑧", Assert::BuildFailsOrTreeClean("hello")),
                true
            )
            .is_none()
        );
        assert!(
            check_assertion(
                site,
                &a("X-⑨", Assert::BuildFailsOrTreeClean("hello")),
                false
            )
            .is_some()
        );
    }

    #[test]
    fn site_rejects_assertion_uses_in_process_check_site() {
        let tmp = scratch_dir().expect("临时目录");
        let site = tmp.path();
        std::fs::write(
            site.join("sep-site.toml"),
            "github = \"javascript:alert(1)\"\n",
        )
        .expect("写");
        assert!(
            check_assertion(site, &a("X-①", Assert::SiteRejects("sep-site.toml")), false).is_none()
        );
        std::fs::write(site.join("sep-site.toml"), "license = \"MIT\"\n").expect("写");
        assert!(
            check_assertion(site, &a("X-①", Assert::SiteRejects("sep-site.toml")), false).is_some()
        );
    }
}
