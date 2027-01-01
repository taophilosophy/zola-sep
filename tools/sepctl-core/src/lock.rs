//! 第三方产物完整性校验（迁移自 `scripts/verify-third-party-lock.py`）。
//!
//! 把随主题分发的 `MathJax` / SRE / littlefoot / 字体等第三方文件的 SHA-256
//! 钉进 `THIRD-PARTY.lock`，比对工作树，发现被改动或替换。
//!
//! 设计上照搬原脚本的两条硬约束：
//!   * **组定义写在代码里**（`GROUPS`），不从锁文件反向读组——否则"删掉一组"
//!     就能静默通过，这正是这条门禁要防的事。
//!   * 聚合公式一字不动：`sha256( Σ "sha256(file)  rel_path\n" )`，且文件按
//!     **posix 相对路径字符串**排序。`Path` 排序在 Windows 大小写不敏感、Linux 区分，
//!     `PUA.js` 会落到不同位置，两端就会算出不同的聚合值。
//!
//! 加强的一处：`count` 也参与比对（原脚本写了 `count` 却从未校验，等于漏检——
//! 少一个字体文件只要聚合值没被重算过就不会被发现）。

use crate::Error;
use crate::format::Finding;
use regex::Regex;
use sha2::{Digest, Sha256};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// 一个第三方组的定义。
#[derive(Debug, Clone, Copy)]
pub struct Group {
    /// 组名（锁文件里的 `[name]`）。
    pub name: &'static str,
    /// 版本串（人读，不参与校验）。
    pub version: &'static str,
    /// 许可证（人读，不参与校验）。
    pub license: &'static str,
    /// 来源 URL（人读，不参与校验）。
    pub source: &'static str,
    /// 文件 glob（相对仓库根；`*` 只出现在最后一段）。
    pub patterns: &'static [&'static str],
}

/// 第三方产物组。T12 起是 15 组（新增 `axe-core`，测试期依赖，不进站点产物）。
pub const GROUPS: &[Group] = &[
    Group {
        name: "mathjax-tex-svg",
        version: "4.1.3",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        patterns: &["static/mathjax/tex-svg.js"],
    },
    Group {
        name: "mathjax-tex-extensions",
        version: "4.1.3",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        patterns: &["static/mathjax/input/tex/extensions/*.js"],
    },
    Group {
        name: "mathjax-sre-worker",
        version: "4.1.3 (SRE 4.1.2)",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        patterns: &["static/mathjax/sre/speech-worker.js"],
    },
    Group {
        name: "mathjax-sre-require",
        version: "4.1.3",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        patterns: &[
            "static/mathjax/sre/require.mjs",
            "static/mathjax/sre/require.d.mts",
        ],
    },
    Group {
        name: "mathjax-mathmaps",
        version: "4.1.3",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/mathjax/-/mathjax-4.1.3.tgz",
        patterns: &["static/mathjax/sre/mathmaps/*.json"],
    },
    Group {
        name: "mathjax-newcm-font",
        version: "4.1.3",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/@mathjax/mathjax-newcm-font/-/mathjax-newcm-font-4.1.3.tgz",
        patterns: &[
            "static/mathjax/fonts/mathjax-newcm-font/package.json",
            "static/mathjax/fonts/mathjax-newcm-font/svg.js",
            "static/mathjax/fonts/mathjax-newcm-font/svg/dynamic/*.js",
        ],
    },
    Group {
        name: "mathjax-mhchem-font",
        version: "4.1.3",
        license: "Apache-2.0",
        source: "https://registry.npmjs.org/@mathjax/mathjax-mhchem-font-extension/-/mathjax-mhchem-font-extension-4.1.3.tgz",
        patterns: &[
            "static/mathjax/fonts/mathjax-mhchem-font-extension/package.json",
            "static/mathjax/fonts/mathjax-mhchem-font-extension/svg.js",
        ],
    },
    Group {
        name: "littlefoot-js",
        version: "4.1.4",
        license: "MIT",
        source: "https://github.com/davidchambers/littlefoot/releases/tag/v4.1.4",
        patterns: &["static/js/littlefoot.js"],
    },
    Group {
        name: "littlefoot-css",
        version: "4.1.4",
        license: "MIT",
        source: "https://github.com/davidchambers/littlefoot/releases/tag/v4.1.4",
        patterns: &["sass/css/littlefoot.scss"],
    },
    Group {
        name: "medium-zoom",
        version: "1.1.2",
        license: "MIT",
        source: "https://registry.npmjs.org/medium-zoom/-/medium-zoom-1.1.2.tgz",
        patterns: &[
            "static/js/medium-zoom.min.js",
            "static/js/medium-zoom.LICENSE.txt",
        ],
    },
    Group {
        name: "fonts-lxgwwenkaigb",
        version: "LXGW WenKai GB 1.530",
        license: "SIL OFL 1.1",
        source: "https://github.com/lxgw/LxGWTeXWen/releases/tag/v1.530",
        patterns: &["static/fonts/lxgwwenkaigb/*.woff2"],
    },
    Group {
        name: "fonts-lxgwwenkaimonogb",
        version: "LXGW WenKai Mono GB 1.530",
        license: "SIL OFL 1.1",
        source: "https://github.com/lxgw/LxGWTeXWen/releases/tag/v1.530",
        patterns: &["static/fonts/lxgwwenkaimonogb/*.woff2"],
    },
    Group {
        name: "fonts-sourcesanspro",
        version: "Source Sans Pro v24 (Google Fonts static)",
        license: "SIL OFL 1.1",
        source: "https://github.com/google/fonts/raw/main/ofl/sourcesans3/SourceSans3%5Bopsz%2Cwght%5D.ttf",
        patterns: &["static/fonts/sourcesanspro/*.woff2"],
    },
    Group {
        name: "axe-core",
        // axe 是**测试期**依赖（浏览器套件的 a11y 断言），不进站点产物，但同样要钉住：
        // 换一份 axe.min.js 就能让整套 a11y 结论变样，这是最容易被忽略的一处供应链面。
        version: "4.14.1",
        license: "MPL-2.0",
        source: "https://registry.npmjs.org/axe-core/-/axe-core-4.14.1.tgz",
        patterns: &["tests/vendor/axe-core/axe.min.js"],
    },
    Group {
        name: "fonts-license",
        version: "SIL OFL 1.1",
        license: "SIL OFL 1.1",
        source: "https://openfontlicense.org/open-font-license-official-text/",
        patterns: &["static/fonts/OFL.txt"],
    },
];

/// 锁文件里的一个组。
#[derive(Debug, Clone, Default)]
pub struct LockEntry {
    /// `sha256` 行。
    pub sha256: String,
    /// `count` 行（本轮起参与校验）。
    pub count: Option<usize>,
}

/// 一次校验的结果。
#[derive(Debug, Clone)]
pub struct LockReport {
    /// 通过的组名（按 `GROUPS` 顺序），子命令据此打印 `ok …` 行。
    pub passed: Vec<(String, usize)>,
    /// 全部诊断。
    pub findings: Vec<Finding>,
}

/// 校验仓库根 `root` 下的 `THIRD-PARTY.lock`。
///
/// # Errors
///
/// 锁文件缺失或读取/哈希计算失败时返回错误。
pub fn verify(root: &Path) -> Result<LockReport, Error> {
    verify_with(root, &root.join("THIRD-PARTY.lock"))
}

/// 校验指定锁文件，glob 仍相对 `root`。
///
/// 拆成两个入口是因为 `--lock FILE` 可以让锁文件不在仓库根，
/// 但 `static/…` 的 glob 必须始终相对仓库根，否则聚合值会全变。
///
/// # Errors
///
/// 锁文件缺失、读取失败或组内文件哈希计算失败时返回错误。
pub fn verify_with(root: &Path, lock_path: &Path) -> Result<LockReport, Error> {
    if !lock_path.is_file() {
        return Err(Error::Other(format!(
            "缺少 {}；先用 --print 生成",
            lock_path.display()
        )));
    }
    let text = std::fs::read_to_string(lock_path).map_err(|error| Error::io(lock_path, error))?;
    let entries = parse_lock(&text);
    let mut report = LockReport {
        passed: Vec::new(),
        findings: Vec::new(),
    };
    for group in GROUPS {
        let files = files_of(root, group.patterns);
        let Some(entry) = entries.get(group.name) else {
            report.findings.push(Finding::error(
                format!("lock/unregistered:{}", group.name),
                format!("{} 未在锁文件中登记", group.name),
            ));
            continue;
        };
        // 先查文件数，再查哈希。顺序反过来会让"删掉一个文件"报成
        // "哈希不符（期望 xxx，实际 e3b0c442…）"——空集合的哈希，读者根本
        // 看不出是少了文件还是内容变了。旧 Python 脚本两版都有这个毛病。
        if let Some(expected) = entry.count
            && expected != files.len()
        {
            let missing = missing_literals(root, group.patterns);
            let detail = if missing.is_empty() {
                format!(
                    "{} 文件数不符（期望 {expected}，实际 {}）",
                    group.name,
                    files.len()
                )
            } else {
                format!(
                    "{} 缺文件：{}（期望 {expected} 个，实际 {} 个）",
                    group.name,
                    missing.join("、"),
                    files.len()
                )
            };
            report
                .findings
                .push(Finding::error(format!("lock/count:{}", group.name), detail));
            continue;
        }
        let actual = aggregate(root, &files)?;
        if entry.sha256 != actual {
            report.findings.push(Finding::error(
                format!("lock/hash:{}", group.name),
                format!(
                    "{} 哈希不符（期望 {}，实际 {actual}）",
                    group.name, entry.sha256
                ),
            ));
            continue;
        }
        report.passed.push((group.name.to_string(), files.len()));
    }
    Ok(report)
}

/// 解析锁文件文本，返回 组名 → 条目。
///
/// 解析方式与旧脚本一致（按 `\n[` 切块），而不是重新 TOML 解析：
/// 旧脚本容忍锁文件里非法的 TOML（例如 `version = 4.1.3` 是裸浮点），
/// 换成真解析会因解析失败而误报。
#[must_use]
pub fn parse_lock(text: &str) -> std::collections::BTreeMap<String, LockEntry> {
    let mut entries = std::collections::BTreeMap::new();
    for block in text.split("\n[") {
        if !block.contains(']') {
            continue;
        }
        let Some((header, body)) = block.split_once(']') else {
            continue;
        };
        let name = header.trim();
        if name.is_empty() {
            continue;
        }
        let mut entry = LockEntry::default();
        for line in body.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("sha256") {
                if let Some(value) = rest.split_once('=') {
                    entry.sha256 = value.1.trim().to_string();
                }
            } else if let Some(rest) = trimmed.strip_prefix("count")
                && let Some(value) = rest.split_once('=')
            {
                entry.count = value.1.trim().parse::<usize>().ok();
            }
        }
        if !entry.sha256.is_empty() || entry.count.is_some() {
            entries.insert(name.to_string(), entry);
        }
    }
    entries
}

/// 列出 glob 里**字面量部分**缺失的路径，用于把"少了哪个文件"写进错误消息。
/// 带 `*` 的模式无法预知应有哪几个文件，只在文件数不符时由调用方报告总数。
fn missing_literals(root: &Path, patterns: &[&str]) -> Vec<String> {
    let mut missing = Vec::new();
    for pattern in patterns {
        if pattern.contains('*') {
            continue;
        }
        if !root.join(pattern).is_file() {
            missing.push((*pattern).to_string());
        }
    }
    missing
}

/// 按 glob 收集文件，按 posix 相对路径排序。
#[must_use]
pub fn files_of(root: &Path, patterns: &[&str]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for pattern in patterns {
        found.extend(glob(root, pattern));
    }
    found.sort_by_key(|path| relative_posix(root, path));
    found.dedup();
    found
}

/// 极简 glob：只支持最后一段里的 `*`（本仓所有模式都只有这一种形态）。
#[must_use]
pub fn glob(root: &Path, pattern: &str) -> Vec<PathBuf> {
    let (dir_part, file_part) = match pattern.rsplit_once('/') {
        Some((dir, file)) => (dir, file),
        None => ("", pattern),
    };
    let dir = if dir_part.is_empty() {
        root.to_path_buf()
    } else {
        root.join(dir_part)
    };
    if !file_part.contains('*') {
        let path = dir.join(file_part);
        return if path.is_file() {
            vec![path]
        } else {
            Vec::new()
        };
    }
    let Ok(regex) = Regex::new(&format!(
        "^{}$",
        regex_escape(file_part).replace(r"\*", ".*")
    )) else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        if !entry.path().is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if regex.is_match(&name) {
            out.push(entry.path());
        }
    }
    out
}

/// 转义正则元字符（保留 `*`，调用方再把它换成 `.*`）。
fn regex_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if matches!(
            ch,
            '.' | '+' | '(' | ')' | '[' | ']' | '{' | '}' | '^' | '$' | '|' | '\\'
        ) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

/// 聚合值：对"每文件 sha256 + 两个空格 + posix 相对路径 + `\n`"排序拼接后再取 sha256。
///
/// # Errors
///
/// 读取文件失败时返回 IO 错误。
pub fn aggregate(root: &Path, files: &[PathBuf]) -> Result<String, Error> {
    let mut hasher = Sha256::new();
    for file in files {
        let bytes = std::fs::read(file).map_err(|error| Error::io(file, error))?;
        let digest = hex(&hash_bytes(&bytes));
        hasher.update(format!("{digest}  {}\n", relative_posix(root, file)).as_bytes());
    }
    Ok(hex(&hasher.finalize()))
}

/// 单文件 sha256。
#[must_use]
pub fn hash_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher.finalize().to_vec()
}

/// 小写十六进制编码。
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// 相对 `root` 的 posix 路径。
#[must_use]
pub fn relative_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 渲染整份锁文件内容（`--print`）。
///
/// # Errors
///
/// 计算聚合哈希失败时返回 IO 错误。
pub fn render(root: &Path) -> Result<String, Error> {
    let mut lines: Vec<String> = vec![
        "# THIRD-PARTY.lock —— 随主题分发的第三方产物完整性清单。".to_string(),
        "# 每组 sha256 = 对“每文件 sha256 + 相对路径”排序拼接后再取 sha256；".to_string(),
        "# 用 sepctl lock 比对工作树。".to_string(),
        "# Pagefind 不随主题分发（构建后由站点生成），故不在此列。".to_string(),
        String::new(),
    ];
    for group in GROUPS {
        let files = files_of(root, group.patterns);
        lines.push(format!("[{}]", group.name));
        lines.push(format!("version = {}", group.version));
        lines.push(format!("license = {}", group.license));
        lines.push(format!("source = {}", group.source));
        lines.push(format!("count = {}", files.len()));
        lines.push(format!("sha256 = {}", aggregate(root, &files)?));
        lines.push(String::new());
    }
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_of_empty_is_empty() {
        assert_eq!(hex(&[]), "");
        assert_eq!(hex(&[0x00, 0x0f, 0xff]), "000fff");
    }

    #[test]
    fn sha256_of_known_vector() {
        // "abc" 的 sha256 是教科书向量，用来钉住 sha2 用法没写错。
        assert_eq!(
            hex(&hash_bytes(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn parse_lock_reads_sha_and_count() {
        let text = "# 头注释\n\n[group-a]\nversion = 1.0\ncount = 3\nsha256 = abcd\n\n[group-b]\nsha256 = ef01\n";
        let entries = parse_lock(text);
        assert_eq!(entries["group-a"].sha256, "abcd");
        assert_eq!(entries["group-a"].count, Some(3));
        assert_eq!(entries["group-b"].sha256, "ef01");
        assert_eq!(entries["group-b"].count, None);
    }

    #[test]
    fn glob_matches_single_star_component() {
        let root = scratch_dir("glob");
        std::fs::create_dir_all(root.join("static/fonts")).expect("建目录");
        std::fs::write(root.join("static/fonts/a.woff2"), b"a").expect("写 a");
        std::fs::write(root.join("static/fonts/b.woff2"), b"b").expect("写 b");
        std::fs::write(root.join("static/fonts/c.txt"), b"c").expect("写 c");
        let mut names: Vec<String> = glob(&root, "static/fonts/*.woff2")
            .iter()
            .map(|path| relative_posix(&root, path))
            .collect();
        names.sort();
        assert_eq!(names, vec!["static/fonts/a.woff2", "static/fonts/b.woff2"]);
    }

    #[test]
    fn glob_of_missing_file_is_empty() {
        let root = scratch_dir("glob-missing");
        assert_eq!(glob(&root, "static/nope.js"), Vec::<PathBuf>::new());
    }

    #[test]
    fn aggregate_is_order_sensitive_and_path_aware() {
        let root = scratch_dir("aggregate");
        std::fs::create_dir_all(root.join("static")).expect("建目录");
        std::fs::write(root.join("static/b.txt"), b"b").expect("写 b");
        std::fs::write(root.join("static/a.txt"), b"a").expect("写 a");
        let files = files_of(&root, &["static/*.txt"]);
        assert_eq!(
            files
                .iter()
                .map(|path| relative_posix(&root, path))
                .collect::<Vec<_>>(),
            vec!["static/a.txt", "static/b.txt"]
        );
        let forward = aggregate(&root, &files).expect("聚合");
        let mut reversed = files.clone();
        reversed.reverse();
        let backward = aggregate(&root, &reversed).expect("聚合");
        assert_ne!(forward, backward, "顺序必须影响聚合值");
    }

    #[test]
    fn render_changes_only_the_command_name() {
        let root = scratch_dir("render");
        let text = render(&root).expect("渲染");
        assert!(text.contains("# 用 sepctl lock 比对工作树。"));
        assert!(!text.contains("python3"));
        assert!(text.contains("[mathjax-tex-svg]"));
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "sepctl-lock-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|d| d.as_nanos())
        ));
        std::fs::create_dir_all(&base).expect("建临时目录");
        base
    }
}
