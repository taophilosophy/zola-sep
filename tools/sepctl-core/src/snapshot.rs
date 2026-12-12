//! 结构快照：抽取导航/侧栏/TOC/题区/文末/页脚/head 的关键片段（迁移自 `scripts/snapshot.py`）。
//!
//! 不做全页快照（cachebust、base_url、日期都会变），只比对稳定结构片段。
//!
//! **等价性判定就是"4 个快照零 diff"**（ARCH §6.7）：任一字符不同都会让四个用例全红，
//! 所以这里不做"看起来差不多"的实现——正则、归一化顺序、拼接格式全部照抄：
//!   * 匹配方式是"文档序第一个匹配 + `.*?` 惰性"，等价于 `(?s)` + `Regex::find`；
//!   * 四条归一化的**顺序不可调换**（URL 先吃掉 `?h=`，再单独兜底残留的 `?h=`）；
//!   * 序列化是 `trim() + "\n"`，块间用一个 `\n` 连接，块内是 `<!-- key -->\n片段`。

use crate::format::Finding;
use regex::Regex;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 一个快照用例。
#[derive(Debug, Clone, Copy)]
pub struct SnapshotCase {
    /// 快照文件名（不含 `.html`）。
    pub name: &'static str,
    /// 相对 `public/` 的页面路径。
    pub page: &'static str,
    /// 该用例要抽取的片段键，顺序即输出顺序。
    pub keys: &'static [&'static str],
}

/// 4 个用例（对齐旧脚本的 `CASES`）。
///
/// 首页按设计不显示侧栏（specs/079：首页只做入口），因此不取 `sidebar` 片段。
pub const CASES: &[SnapshotCase] = &[
    SnapshotCase {
        name: "home",
        page: "index.html",
        keys: &["csp", "theme_init", "topnav", "footer"],
    },
    SnapshotCase {
        name: "entry",
        page: "demo/entry/index.html",
        keys: &[
            "csp",
            "sidebar",
            "toc",
            "entry_meta",
            "doc_footer",
            "footer",
        ],
    },
    SnapshotCase {
        name: "entry_en",
        page: "en/demo/entry/index.html",
        keys: &[
            "csp",
            "sidebar",
            "toc",
            "entry_meta",
            "doc_footer",
            "footer",
        ],
    },
    SnapshotCase {
        name: "404",
        page: "404.html",
        keys: &["csp", "theme_init"],
    },
];

/// 全部片段键（顺序无关，仅用于预热正则缓存）。
const ALL_KEYS: &[&str] = &[
    "csp",
    "theme_init",
    "topnav",
    "sidebar",
    "toc",
    "entry_meta",
    "doc_footer",
    "footer",
];

/// 片段键 → 正则源码（对齐旧脚本的 `PATTERNS`）。
///
/// 返回 `None` 表示键未登记——那属于程序内部错误（配置写错），调用方按 `4` 退出。
#[must_use]
pub fn pattern_source(key: &str) -> Option<&'static str> {
    Some(match key {
        "csp" => r#"<meta http-equiv="Content-Security-Policy"[^>]*>"#,
        "theme_init" => r#"<script src="[^"]*theme-init\.js[^"]*"[^>]*></script>"#,
        "topnav" => r#"<nav class="sep-topnav"[^>]*>.*?</nav>"#,
        "sidebar" => r#"<aside class="sep-sidebar"[^>]*>.*?</aside>"#,
        "toc" => r#"<aside class="sep-toc"[^>]*>.*?</aside>"#,
        "entry_meta" => r#"<div class="sep-entry-meta"[^>]*>.*?</div>"#,
        "doc_footer" => r#"<footer class="sep-doc-footer"[^>]*>.*?</footer>"#,
        "footer" => r#"<footer class="sep-footer"[^>]*>.*?</footer>"#,
        _ => return None,
    })
}

/// 编译好的片段正则（`(?s)` 对应 Python 的 `re.S`）。
fn compiled(key: &str) -> Option<&'static Regex> {
    static CACHE: OnceLock<std::collections::HashMap<&'static str, Regex>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut map = std::collections::HashMap::new();
        for key in ALL_KEYS {
            let source = pattern_source(key).expect("已登记键必须能取到正则源码");
            let regex = Regex::new(&format!("(?s){source}")).expect("快照正则必须可编译");
            map.insert(*key, regex);
        }
        map
    });
    map.get(key)
}

/// 一条归一化规则。
struct Rule {
    regex: Regex,
    replacement: &'static str,
}

/// 四条归一化，顺序与旧脚本一致。
fn rules() -> &'static [Rule] {
    static CACHE: OnceLock<Vec<Rule>> = OnceLock::new();
    CACHE.get_or_init(|| {
        vec![
            Rule {
                regex: Regex::new(r#"https?://[^"'\s>]+"#).expect("归一化正则必须可编译"),
                replacement: "URL",
            },
            Rule {
                regex: Regex::new(r"\?h=[0-9a-f]+").expect("归一化正则必须可编译"),
                replacement: "?h=HASH",
            },
            Rule {
                regex: Regex::new(r#"datetime="[^"]+""#).expect("归一化正则必须可编译"),
                replacement: r#"datetime="DATE""#,
            },
            // SRI 随资源内容变化，快照不比具体哈希，只比属性存在。
            Rule {
                regex: Regex::new(r#"integrity="sha384-[^"]+""#).expect("归一化正则必须可编译"),
                replacement: r#"integrity="sha384-HASH""#,
            },
        ]
    })
}

/// 归一化一个片段：四条替换 + `trim()` + 结尾换行。
#[must_use]
pub fn normalize(fragment: &str) -> String {
    let mut text = fragment.to_string();
    for rule in rules() {
        text = rule.regex.replace_all(&text, rule.replacement).into_owned();
    }
    format!("{}\n", text.trim())
}

/// 快照抽取失败的两种情形——旧脚本用 `SystemExit` 直接终止整个进程。
#[derive(Debug, Clone)]
pub enum SnapshotAbort {
    /// 构建产物缺失，或快照目录不可写。
    MissingArtifact(PathBuf),
    /// 页面里找不到某个片段。
    MissingFragment {
        /// 页面路径。
        page: PathBuf,
        /// 片段键。
        key: &'static str,
    },
}

impl std::fmt::Display for SnapshotAbort {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MissingArtifact(path) => {
                write!(f, "缺少构建产物：{}（先运行 zola build）", path.display())
            }
            Self::MissingFragment { page, key } => {
                write!(f, "{} 缺少片段 {key}", page.display())
            }
        }
    }
}

impl std::error::Error for SnapshotAbort {}

/// 抽取一个用例的完整快照文本。
pub fn extract(public: &Path, case: &SnapshotCase) -> Result<String, SnapshotAbort> {
    let page = public.join(case.page);
    if !page.is_file() {
        return Err(SnapshotAbort::MissingArtifact(page));
    }
    let Ok(text) = read_text(&page) else {
        return Err(SnapshotAbort::MissingArtifact(page));
    };
    let mut out: Vec<String> = Vec::with_capacity(case.keys.len());
    for &key in case.keys {
        let Some(regex) = compiled(key) else {
            return Err(SnapshotAbort::MissingFragment {
                page,
                key: "（未登记的片段键）",
            });
        };
        let Some(matched) = regex.find(&text) else {
            return Err(SnapshotAbort::MissingFragment { page, key });
        };
        out.push(format!("<!-- {key} -->\n{}", normalize(matched.as_str())));
    }
    Ok(out.join("\n"))
}

/// 一次运行的结果。
#[derive(Debug, Clone, Default)]
pub struct SnapshotOutcome {
    /// `--update` 模式下被重写的文件名（相对 `root`，OS 分隔符），由子命令按序打印。
    pub updated: Vec<String>,
    /// 比对模式下通过的用例名。
    pub passed: Vec<&'static str>,
    /// 诊断（失败用例、缺快照等）。
    pub findings: Vec<Finding>,
}

/// 运行快照比对或更新。
///
/// `root` 只用于生成报告里的相对路径（`tests/snapshots/home.html`），
/// 与旧脚本的 `target.relative_to(ROOT)` 一致。
pub fn run(
    root: &Path,
    public: &Path,
    snapshots: &Path,
    update: bool,
) -> Result<SnapshotOutcome, SnapshotAbort> {
    if std::fs::create_dir_all(snapshots).is_err() {
        return Err(SnapshotAbort::MissingArtifact(snapshots.to_path_buf()));
    }
    let mut outcome = SnapshotOutcome::default();
    for case in CASES {
        let current = extract(public, case)?;
        let target = snapshots.join(format!("{}.html", case.name));
        let target_rel = target
            .strip_prefix(root)
            .unwrap_or(&target)
            .display()
            .to_string();
        if update {
            if std::fs::write(&target, current.as_bytes()).is_err() {
                return Err(SnapshotAbort::MissingArtifact(target));
            }
            outcome.updated.push(target_rel);
            continue;
        }
        if !target.is_file() {
            outcome.findings.push(Finding::bare_error(
                format!("snapshot/missing:{}", case.name),
                format!("缺少快照 {target_rel}；用 --update 生成"),
            ));
            continue;
        }
        let expected = read_snapshot(&target)?;
        if current == expected {
            outcome.passed.push(case.name);
            continue;
        }
        let file_name = target
            .file_name()
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        outcome.findings.push(Finding::bare_error(
            format!("snapshot/diff:{}", case.name),
            unified_diff(&file_name, &expected, &current),
        ));
    }
    Ok(outcome)
}

/// 读一个文本文件，并按 Python 的**通用换行**（`newline=None`）规则折叠行尾。
///
/// 这条不是"防御性编程"，是等价性的硬要求：`public/` 在 Windows 上构建出来的
/// HTML 是 CRLF 的，而旧脚本用 `Path.read_text()`（文本模式）把 `\r\n`→`\n`、
/// 单独的 `\r`→`\n`。不折的话，快照里的每个 CRLF 行都会和提交版差一个字节，
/// 4 个用例全红——第一次迁移时就踩到了这个坑。
fn read_text(path: &Path) -> Result<String, SnapshotAbort> {
    std::fs::read(path)
        .map(|bytes| universal_newlines(&String::from_utf8_lossy(&bytes)))
        .map_err(|_| SnapshotAbort::MissingArtifact(path.to_path_buf()))
}

/// 通用换行折叠：`\r\n` → `\n`，再 `\r` → `\n`。
#[must_use]
pub fn universal_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// 读快照文件，并做同样的通用换行折叠。
fn read_snapshot(path: &Path) -> Result<String, SnapshotAbort> {
    read_text(path)
}

/// 生成 unified diff（只给人读，不参与判定）。
fn unified_diff(name: &str, expected: &str, current: &str) -> String {
    use similar::TextDiff;
    let diff = TextDiff::from_lines(expected, current);
    diff.unified_diff()
        .context_radius(3)
        .header(&format!("{name} (committed)"), &format!("{name} (current)"))
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_replaces_in_the_documented_order() {
        let raw = concat!(
            r#"<meta content="https://taophilosophy.github.io/zola-sep/css/tokens.css?h=ab12cd">"#,
            r#"<time datetime="2026-12-12">"#,
            r#"<script integrity="sha384-AAAA"></script>"#,
        );
        assert_eq!(
            normalize(raw),
            concat!(
                r#"<meta content="URL">"#,
                r#"<time datetime="DATE">"#,
                r#"<script integrity="sha384-HASH"></script>"#,
                "\n",
            )
        );
    }

    #[test]
    fn normalize_keeps_query_hash_outside_urls() {
        // 归一化只把 `?h=` 换成 `?h=HASH`，不吞掉相对路径。
        assert_eq!(
            normalize(r#"<img src="/a.png?h=00ff">"#),
            "<img src=\"/a.png?h=HASH\">\n"
        );
    }

    #[test]
    fn normalize_trims_and_appends_a_newline() {
        assert_eq!(normalize("\n\n  <x/>  \n\n"), "<x/>\n");
    }

    #[test]
    fn first_match_wins_and_is_lazy() {
        let text = r#"<nav class="sep-topnav">A</nav><nav class="sep-topnav">B</nav>"#;
        let regex = compiled("topnav").expect("topnav 已登记");
        assert_eq!(
            regex.find(text).map(|m| m.as_str()),
            Some(r#"<nav class="sep-topnav">A</nav>"#)
        );
    }

    #[test]
    fn every_case_key_has_a_pattern() {
        for case in CASES {
            for key in case.keys {
                assert!(pattern_source(key).is_some(), "缺正则：{key}");
                assert!(compiled(key).is_some(), "正则未编译：{key}");
            }
        }
    }

    #[test]
    fn extract_reports_missing_artifact() {
        let temp = scratch_dir("missing-artifact");
        let error = extract(&temp, &CASES[0]).expect_err("空目录必然缺产物");
        assert!(matches!(error, SnapshotAbort::MissingArtifact(_)));
        assert!(error.to_string().contains("缺少构建产物"));
    }

    #[test]
    fn extract_reports_missing_fragment() {
        let temp = scratch_dir("missing-fragment");
        std::fs::write(temp.join("index.html"), "<html></html>").expect("写夹具");
        let error = extract(&temp, &CASES[0]).expect_err("页面没有 csp 片段");
        assert!(error.to_string().contains("缺少片段 csp"));
    }

    #[test]
    fn extract_joins_blocks_with_single_newline() {
        let temp = scratch_dir("join");
        std::fs::write(
            temp.join("index.html"),
            concat!(
                r#"<meta http-equiv="Content-Security-Policy" content="default-src 'self'">"#,
                r#"<script src="/js/theme-init.js?h=abcdef"></script>"#,
                r#"<nav class="sep-topnav">T</nav>"#,
                r#"<footer class="sep-footer">F</footer>"#,
            ),
        )
        .expect("写夹具");
        let text = extract(&temp, &CASES[0]).expect("应能抽取");
        assert_eq!(
            text,
            concat!(
                "<!-- csp -->\n",
                r#"<meta http-equiv="Content-Security-Policy" content="default-src 'self'">"#,
                "\n\n",
                "<!-- theme_init -->\n",
                r#"<script src="/js/theme-init.js?h=HASH"></script>"#,
                "\n\n",
                "<!-- topnav -->\n",
                r#"<nav class="sep-topnav">T</nav>"#,
                "\n\n",
                "<!-- footer -->\n",
                r#"<footer class="sep-footer">F</footer>"#,
                "\n",
            )
        );
    }

    /// 建一个唯一临时目录（core 不引入 `tempfile` 运行时依赖）。
    fn scratch_dir(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "sepctl-snapshot-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default()
        ));
        std::fs::create_dir_all(&base).expect("建临时目录");
        base
    }
}
