//! `languages`：`config.languages` 里声明的每种语言都必须真有内容（specs/086 T-35）。
//!
//! ## 为什么这条检查值得存在
//!
//! 站点抄了一份多语言 `zola.toml`、却只写了中文内容时，Zola **不会让构建失败**
//! （实测 0.23.6：声明 `[languages.ar]` 而 content 里没有任何 ar 文件，构建照样过），
//! 但它会给每种声明的语言都生成一份**空壳页面**——`public/ar/index.html` 里
//! `<h1>` 为空，只是把默认语言的分区骨架套上了 ar 的 `lang`。读者点进语言切换器
//! 看到的是一片空白，而 CI 全绿。这比构建失败更难发现，所以要在构建前点名。
//!
//! 第二轮审计里 duckquill 的构建失败（`@/` 链接解析不到 `_index.ar.md`）是同一个
//! 病根的另一副面孔：**配置说有这种语言，内容层却没有对应文件**。两种症状都值得挡。
//!
//! ## 判定口径：按 Zola 的真实约定，不按想象
//!
//! Zola 多语言的唯一约定是**文件名后缀**：`content/a.md` 是默认语言，
//! `content/a.en.md` 是英文版。front matter 里的 `lang` 字段**不参与**语言归属
//! （那是站点侧自己的元数据，本仓构建器就靠它给页面记源语言），`content/<code>/`
//! 目录也**不是**语言约定（那是内容分区）。三条都已实测确认，写在这里防止有人
//! 按"常识"改回目录或 front matter。
//!
//! 因此：某语言"有内容" ⇔ `content/**/*.md` 里存在以 `.<code>.md` 结尾的文件。
//! 默认语言额外接受"没有任何语言后缀"的文件（`a.md`、`_index.md`）。

use crate::Error;
use crate::format::Finding;
use std::collections::BTreeSet;
use std::path::Path;
use walkdir::WalkDir;

/// 一次检查的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// `config.languages` 声明的语言（含默认语言，排序）。
    pub declared: Vec<String>,
    /// 实际有内容的语言。
    pub covered: Vec<String>,
    /// 诊断。
    pub findings: Vec<Finding>,
    /// 扫到的 `.md` 文件数（报告用）。
    pub files: usize,
}

impl Report {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == crate::format::Level::Error)
    }
}

/// 执行语言完整性检查。
///
/// `config` 是站点 `zola.toml` 的解析结果（`languages` 与 `default_language` 都在顶层）。
///
/// # Errors
///
/// 遍历 `content/` 目录失败时返回错误。
pub fn check(root: &Path, config: &toml::Value) -> Result<Report, Error> {
    let mut declared: BTreeSet<String> = BTreeSet::new();
    let default_language = config
        .get("default_language")
        .and_then(toml::Value::as_str)
        .unwrap_or("en")
        .to_string();
    declared.insert(default_language.clone());
    if let Some(languages) = config.get("languages").and_then(toml::Value::as_table) {
        for (code, value) in languages {
            // `[languages.xx]` 必须是表；写成裸值时 Zola 自己会报错，这里不重复判。
            if value.is_table() {
                declared.insert(code.clone());
            }
        }
    }
    let declared_vec: Vec<String> = declared.iter().cloned().collect();

    let content = root.join("content");
    if !content.is_dir() {
        return Ok(Report {
            declared: declared_vec,
            covered: Vec::new(),
            findings: vec![Finding::error(
                "languages/no-content",
                format!("{} 不存在；无法判断各语言是否有内容", content.display()),
            )],
            files: 0,
        });
    }

    let mut covered: BTreeSet<String> = BTreeSet::new();
    let mut files = 0usize;
    for entry in WalkDir::new(&content).sort_by_file_name() {
        let entry = entry.map_err(|error| Error::Other(format!("遍历 content 失败：{error}")))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let Some(name) = entry.path().file_name().and_then(|value| value.to_str()) else {
            continue;
        };
        if name.strip_suffix(".md").is_none() {
            continue;
        }
        files = files.saturating_add(1);
        match language_suffix(name, &declared) {
            Some(code) => {
                covered.insert(code);
            }
            None => {
                // 没有语言后缀＝默认语言（Zola 的规则）。
                covered.insert(default_language.clone());
            }
        }
    }

    let mut findings = Vec::new();
    for code in &declared_vec {
        if !covered.contains(code) {
            findings.push(
                Finding::error(
                    format!("languages/empty:{code}"),
                    format!(
                        "config 声明了语言 {code}，但 content/ 下没有任何 `*.{code}.md` 文件；Zola 0.23.6 不会因此失败，而是给该语言生成一份空壳页面（实测 /ar/index.html 的 h1 为空）"
                    ),
                )
                .with_hint(format!(
                    "给该语言补内容（如 `content/a.{code}.md`），或从 config 的 [languages.{code}] 删掉它"
                )),
            );
        }
    }

    Ok(Report {
        declared: declared_vec,
        covered: covered.into_iter().collect(),
        findings,
        files,
    })
}

/// 文件名里的语言后缀：`a.en.md` → `en`；无后缀或后缀不在声明集里 → `None`。
///
/// 后缀必须在 `declared` 里才算：`notes.v2.md` 这种不是语言（把 `v2` 当语言
/// 会让"某语言有内容"出现假阳性，反过来漏掉真语言也一样糟）。
fn language_suffix(name: &str, declared: &BTreeSet<String>) -> Option<String> {
    let stem = name.strip_suffix(".md")?;
    let (_, code) = stem.rsplit_once('.')?;
    if declared.contains(code) {
        Some(code.to_string())
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    fn scratch(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "sepctl-lang-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(root.join("content")).expect("建 content");
        root
    }

    fn config(languages: &[&str]) -> toml::Value {
        let mut text =
            String::from("base_url = \"https://example.com/\"\ndefault_language = \"zh\"\n");
        for code in languages {
            let _ = write!(text, "[languages.{code}]\ntitle = \"{code}\"\n");
        }
        toml::from_str(&text).expect("配置可解析")
    }

    #[test]
    fn every_declared_language_needs_a_suffixed_file() {
        let root = scratch("missing");
        std::fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"首页\"\n+++\n",
        )
        .expect("写");
        let report = check(&root, &config(&["en", "ar"])).expect("检查");
        assert!(report.has_errors());
        let codes: Vec<&str> = report
            .findings
            .iter()
            .map(|finding| finding.code.as_str())
            .collect();
        assert!(
            codes.iter().any(|code| code == &"languages/empty:en"),
            "{codes:?}"
        );
        assert!(
            codes.iter().any(|code| code == &"languages/empty:ar"),
            "{codes:?}"
        );
        assert_eq!(report.declared, vec!["ar", "en", "zh"]);
        assert_eq!(report.files, 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn language_suffix_counts_as_content() {
        let root = scratch("suffix");
        std::fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"首页\"\n+++\n",
        )
        .expect("写");
        std::fs::write(
            root.join("content/_index.en.md"),
            "+++\ntitle = \"Home\"\n+++\n",
        )
        .expect("写 en");
        let report = check(&root, &config(&["en"])).expect("检查");
        assert!(!report.has_errors(), "{:?}", report.findings);
        assert_eq!(report.covered, vec!["en", "zh"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn front_matter_lang_does_not_count() {
        // 实测结论：Zola 的语言归属只看文件名后缀，front matter 的 `lang` 是站点自用元数据。
        let root = scratch("frontmatter");
        std::fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"首页\"\n+++\n",
        )
        .expect("写");
        std::fs::write(
            root.join("content/a.md"),
            "+++\ntitle = \"A\"\nlang = \"en\"\n+++\n",
        )
        .expect("写");
        let report = check(&root, &config(&["en"])).expect("检查");
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "languages/empty:en"),
            "front matter 的 lang 不应算作 en 的内容：{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn language_directory_does_not_count() {
        // 实测结论：`content/<code>/` 是内容分区，不是语言约定。
        let root = scratch("dir");
        std::fs::write(
            root.join("content/_index.md"),
            "+++\ntitle = \"首页\"\n+++\n",
        )
        .expect("写");
        std::fs::create_dir_all(root.join("content/ar")).expect("建 ar");
        std::fs::write(root.join("content/ar/a.md"), "+++\ntitle = \"أ\"\n+++\n").expect("写");
        let report = check(&root, &config(&["ar"])).expect("检查");
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "languages/empty:ar"),
            "content/ar/ 不应算作 ar 的内容：{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn unknown_suffix_is_not_a_language() {
        let declared: BTreeSet<String> = ["zh", "en"].iter().map(ToString::to_string).collect();
        assert_eq!(
            language_suffix("a.en.md", &declared),
            Some("en".to_string())
        );
        assert_eq!(language_suffix("a.md", &declared), None);
        // `notes.v2.md` 的 `v2` 不是声明语言，不能被当成语言。
        assert_eq!(language_suffix("notes.v2.md", &declared), None);
        assert_eq!(
            language_suffix("_index.zh.md", &declared),
            Some("zh".to_string())
        );
    }
}
