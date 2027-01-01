//! `vendor-pins`：workflow / action 里第三方钉值的机械守卫。
//!
//! 为什么需要它：`pages.yml`（部署）与 `gates.yml`（门禁）都要装 Pagefind。
//! 两份 workflow 各写一份版本与 sha256 是漂移的头号来源——升级时改了一处忘了另一处，
//! 结果是部署腿与门禁腿跑在不同索引上，而两边都是绿的。把钉值收敛到 `env:` 之后，
//! 仍然需要有人"看着"这件事，于是有了这条门禁。
//!
//! 四条断言（对应 T-PF 规格）：
//!   ① 所有 `PAGEFIND_VERSION` 取值相同，且至少出现在两处（两份 workflow 各一处）；
//!   ② 所有 `PAGEFIND_SHA256` 取值相同，且是 64 位小写 hex；
//!   ③ 任何形如 `pagefind_extended-v<X>-…` 的**字面**资产名里的 X 与 ① 一致，
//!      且所有 `./.github/actions/install-pagefind` 调用的 `version:` / `sha256:`
//!      必须是 `${{ env.PAGEFIND_VERSION }}` / `${{ env.PAGEFIND_SHA256 }}`
//!      —— 有人把钉值硬编码进 `with:` 就在这一刻被抓住；
//!   ④ 任何 `tool: pagefind` 形式的 install-action 写法即报错。
//!
//! ④ 的理由必须写在这里而不是只写在 PR 描述里：`taiki-e/install-action` 的收录列表
//! **没有** pagefind，`tool: pagefind@1.6.0` 会 fallback 到 cargo-binstall 去装
//! crates.io 上的**标准版**——它不带中日韩分词，中文站点会静默搜不到词。

use crate::Error;
use crate::format::Finding;
use regex::Regex;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// 版本变量名。
pub const VERSION_KEY: &str = "PAGEFIND_VERSION";
/// 钉值变量名。
pub const SHA256_KEY: &str = "PAGEFIND_SHA256";
/// 仓库内 composite action 的 `uses:` 目标。
pub const ACTION_PATH: &str = "./.github/actions/install-pagefind";

/// 一个文件里扫到的内容。
#[derive(Debug, Default, Clone)]
pub struct Scanned {
    /// 该文件里 `PAGEFIND_VERSION` 的取值。
    pub version: Option<String>,
    /// 该文件里 `PAGEFIND_SHA256` 的取值。
    pub sha256: Option<String>,
    /// 该文件里出现的**字面** `pagefind_extended-v<X>` 资产版本片段。
    pub asset_versions: Vec<String>,
    /// `tool: pagefind…` 的行号。
    pub tool_lines: Vec<u32>,
    /// composite action 调用的行号。
    pub action_calls: Vec<u32>,
    /// `with:` 里把钉值写死（而非引用 env）的行号与原文。
    pub bad_bindings: Vec<(u32, String)>,
    /// 文件里是否出现字面资产名 `pagefind_extended-`。
    pub has_extended_asset: bool,
}

/// 一次检查的结果。
#[derive(Debug, Clone, Default)]
pub struct PinReport {
    /// 被扫描的文件（相对仓库根，posix 风格）。
    pub files: Vec<String>,
    /// 收敛后的版本（全部一致时才有值）。
    pub version: Option<String>,
    /// 收敛后的钉值（全部一致时才有值）。
    pub sha256: Option<String>,
    /// 诊断。
    pub findings: Vec<Finding>,
}

impl PinReport {
    /// 是否存在 error。
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.findings
            .iter()
            .any(|finding| finding.level == crate::format::Level::Error)
    }
}

/// 扫描 `root` 下的全部 workflow 与 composite action。
///
/// # Errors
///
/// 读取文件或遍历 action 失败时返回错误。
#[allow(
    clippy::too_many_lines,
    reason = "四条钉值断言与可复现构建检查共享同一份扫描结果与诊断顺序，拆分反而割裂判定"
)]
pub fn check(root: &Path) -> Result<PinReport, Error> {
    let mut paths: Vec<PathBuf> = Vec::new();
    collect_workflows(&root.join(".github").join("workflows"), &mut paths);
    collect_actions(&root.join(".github").join("actions"), &mut paths)?;
    paths.sort();

    let mut report = PinReport {
        files: paths
            .iter()
            .map(|path| relative_posix(root, path))
            .collect(),
        ..PinReport::default()
    };

    let mut versions: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut digests: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut asset_versions: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for path in &paths {
        let label = relative_posix(root, path);
        let text = std::fs::read_to_string(path).map_err(|error| Error::io(path, error))?;
        let scanned = scan_text(&text);
        if let Some(version) = scanned.version {
            versions.entry(version).or_default().push(label.clone());
        }
        if let Some(digest) = scanned.sha256 {
            digests.entry(digest).or_default().push(label.clone());
        }
        for asset in scanned.asset_versions {
            asset_versions.entry(asset).or_default().push(label.clone());
        }
        for line in scanned.tool_lines {
            report.findings.push(
                Finding::error(
                    format!("vendor-pins/install-action:{label}:{line}"),
                    format!(
                        "{label}:{line} 用 `tool: pagefind` 装 Pagefind —— taiki-e/install-action 不收录它，会 fallback 到 cargo-binstall 装标准版（无中日韩分词）且没有钉值；改用 {ACTION_PATH}"
                    ),
                )
                .at_path(&label)
                .at_line(line),
            );
        }
        // composite action 必须自己拼出 `pagefind_extended-…` 资产名。
        // 纯文本机械检查、不会误报，且与 sha256 钉值互为冗余：
        // 有人把资产名改成标准版，这两条会同时红。
        if label.contains(".github/actions/") && !scanned.has_extended_asset {
            report.findings.push(
                Finding::error(
                    format!("vendor-pins/asset-name:{label}"),
                    format!(
                        "{label} 里没有出现字面资产名 pagefind_extended-；标准版 Pagefind 不支持中日韩分词，资产名被改成标准版即等于静默降级"
                    ),
                )
                .at_path(&label),
            );
        }
        for (line, raw) in scanned.bad_bindings {
            report.findings.push(
                Finding::error(
                    format!("vendor-pins/hardcoded-binding:{label}:{line}"),
                    format!(
                        "{label}:{line} 把钉值写死在 with: 里（{}）；必须引用 env，否则与另一份 workflow 必然漂移",
                        raw.trim()
                    ),
                )
                .at_path(&label)
                .at_line(line),
            );
        }
    }

    if paths.is_empty() {
        report.findings.push(Finding::error(
            "vendor-pins/no-files",
            "没有扫描到任何 workflow 或 composite action；钉值守卫实际上是空转".to_string(),
        ));
        return Ok(report);
    }

    // ⓪ 可复现构建（specs/086 T-24）：模板里一旦出现 `now()`，产物就会带构建时刻，
    // 同提交两次构建不再逐字节一致。这条与钉值守卫同属"同一输入必须同一输出"，
    // 所以挂在这里；扫的是 templates/ 下的全部模板（含 partials／components）。
    let templates = root.join("templates");
    if templates.is_dir() {
        match scan_now_calls(&templates) {
            Ok(hits) => {
                for (file, line) in hits {
                    report.findings.push(
                        Finding::error(
                            format!("vendor-pins/reproducible:{file}:{line}"),
                            format!(
                                "{file}:{line} 调用了 Tera 的 now()：时间戳进产物后，同一提交重复构建的哈希会漂移，可复现构建不成立。改用页面/分区自身的时间字段，或由构建器写入固定值"
                            ),
                        )
                        .at_path(&file)
                        .at_line(line),
                    );
                }
            }
            Err(error) => {
                report.findings.push(Finding::error(
                    "vendor-pins/reproducible:scan",
                    format!("扫描 templates/ 失败：{error}"),
                ));
            }
        }
    }

    // ① 版本唯一
    match versions.len() {
        0 => report.findings.push(Finding::error(
            "vendor-pins/no-version",
            format!("没有任何文件声明 {VERSION_KEY}；钉值守卫无法生效"),
        )),
        1 => {
            if let Some((version, files)) = versions.iter().next() {
                report.version = Some(version.clone());
                if files.len() < 2 {
                    report.findings.push(Finding::error(
                        "vendor-pins/version-single",
                        format!(
                            "{VERSION_KEY} 只出现在 {} 处（{}）；两份 workflow 都要显式声明，否则改一处也不会有人发现",
                            files.len(),
                            files.join(", ")
                        ),
                    ));
                }
            }
        }
        _ => {
            for (version, files) in &versions {
                report.findings.push(Finding::error(
                    format!("vendor-pins/version-drift:{version}"),
                    format!(
                        "{VERSION_KEY} 取值不一致：{version} 出现在 {}",
                        files.join(", ")
                    ),
                ));
            }
        }
    }

    // ② 钉值唯一 + 形态合法
    match digests.len() {
        0 => report.findings.push(Finding::error(
            "vendor-pins/no-sha256",
            format!("没有任何文件声明 {SHA256_KEY}；钉值守卫无法生效"),
        )),
        1 => {
            if let Some((digest, files)) = digests.iter().next() {
                if is_sha256_hex(digest) {
                    report.sha256 = Some(digest.clone());
                } else {
                    report.findings.push(Finding::error(
                        format!("vendor-pins/sha256-shape:{digest}"),
                        format!(
                            "{SHA256_KEY} 必须是 64 位小写 hex（实测 {digest}，长度 {}）",
                            digest.len()
                        ),
                    ));
                }
                if files.len() < 2 {
                    report.findings.push(Finding::error(
                        "vendor-pins/sha256-single",
                        format!("{SHA256_KEY} 只出现在 1 处（{}）", files.join(", ")),
                    ));
                }
            }
        }
        _ => {
            for (digest, files) in &digests {
                report.findings.push(Finding::error(
                    format!("vendor-pins/sha256-drift:{digest}"),
                    format!(
                        "{SHA256_KEY} 取值不一致：{digest} 出现在 {}",
                        files.join(", ")
                    ),
                ));
            }
        }
    }

    // ③ 字面资产名里的版本片段必须与 env 一致
    for (asset_version, files) in &asset_versions {
        if let Some(version) = &report.version
            && version != asset_version
        {
            report.findings.push(Finding::error(
                format!("vendor-pins/asset-drift:{asset_version}"),
                format!(
                    "资产名里的版本 {asset_version}（{}）与 {VERSION_KEY}={version} 不一致",
                    files.join(", ")
                ),
            ));
        }
    }

    // ④ Zola 版本钉值必须与 theme.toml 的 min_version 一致（T-09）。
    check_min_version(root, &paths, &mut report);

    Ok(report)
}

/// `theme.toml` 的 `min_version` ↔ CI 安装的 Zola 版本（T-09）：
/// 扫 workflow/action 里的 `zola@<X>`（taiki-e install-action）、`ZOLA_VERSION: "<X>"`
/// 与 `zola-version:` 输入的 `default: "<X>"`，任一与 `min_version` 不一致即 error。
fn check_min_version(root: &Path, paths: &[PathBuf], report: &mut PinReport) {
    let Ok(theme_text) = std::fs::read_to_string(root.join("theme.toml")) else {
        return;
    };
    let Some(min) = theme_text.lines().find_map(|line| {
        let rest = line.trim().strip_prefix("min_version")?.trim();
        let value = rest.strip_prefix('=')?.trim().trim_matches('"');
        (!value.is_empty()).then(|| value.to_string())
    }) else {
        return;
    };
    let Ok(zola_at) = Regex::new(r"zola@([0-9]+\.[0-9]+\.[0-9]+)") else {
        return;
    };
    let Ok(env_ver) = Regex::new(r#"ZOLA_VERSION:\s*"([0-9]+\.[0-9]+\.[0-9]+)""#) else {
        return;
    };
    let mut seen = 0usize;
    for path in paths {
        let label = relative_posix(root, path);
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let mut found: Vec<String> = Vec::new();
        for caps in zola_at.captures_iter(&text) {
            if let Some(matched) = caps.get(1) {
                found.push(matched.as_str().to_string());
            }
        }
        for caps in env_ver.captures_iter(&text) {
            if let Some(matched) = caps.get(1) {
                found.push(matched.as_str().to_string());
            }
        }
        let lines: Vec<&str> = text.lines().collect();
        for (index, line) in lines.iter().enumerate() {
            if line.trim() != "zola-version:" {
                continue;
            }
            for follow in lines.iter().skip(index.saturating_add(1)).take(8) {
                if let Some(value) = follow.trim().strip_prefix("default:") {
                    let value = value.trim().trim_matches('"');
                    if value.contains('.') {
                        found.push(value.to_string());
                    }
                    break;
                }
            }
        }
        for version in found {
            seen = seen.saturating_add(1);
            if version != min {
                report.findings.push(
                    Finding::error(
                        format!("vendor-pins/zola-version:{label}"),
                        format!(
                            "{label} 钉的 Zola 版本 {version} 与 theme.toml min_version {min} 不一致"
                        ),
                    )
                    .at_path(&label),
                );
            }
        }
    }
    if seen == 0 {
        report.findings.push(Finding::error(
            "vendor-pins/zola-version-missing",
            "没有在 workflow/action 里找到任何 Zola 版本钉值；min_version 守卫空转".to_string(),
        ));
    }
}

/// 扫一段 workflow/action 文本。
///
/// 手写状态机而不是正则一把梭：只有"在 `uses: ./.github/actions/install-pagefind`
/// 之后、缩进更深的那几行"才是该 action 的 `with:`，用正则跨行匹配既慢又会误伤口。
#[must_use]
pub fn scan_text(text: &str) -> Scanned {
    let mut scanned = Scanned::default();
    // 当前 action 调用的缩进；`Some(n)` 表示正处于该调用的 `with:` 块内。
    let mut block_indent: Option<usize> = None;

    for (index, line) in text.lines().enumerate() {
        let lineno = u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX);
        let indent = line.len().saturating_sub(line.trim_start().len());
        let trimmed = line.trim();

        if let Some(base) = block_indent {
            // 空行与注释不结束块；缩进回到 <= base 的实义行结束块。
            if !trimmed.is_empty() && !trimmed.starts_with('#') && indent <= base {
                block_indent = None;
            }
        }

        if let Some(value) = yaml_scalar(line, VERSION_KEY) {
            scanned.version = Some(value);
        }
        if let Some(value) = yaml_scalar(line, SHA256_KEY) {
            scanned.sha256 = Some(value);
        }
        if let Some(asset_pattern) = asset_re() {
            for capture in asset_pattern.captures_iter(line) {
                if let Some(version) = capture.get(1) {
                    scanned.asset_versions.push(version.as_str().to_string());
                }
            }
        }
        if tool_pagefind_re().is_some_and(|pattern| pattern.is_match(line)) {
            scanned.tool_lines.push(lineno);
        }
        if line.contains("pagefind_extended-") {
            scanned.has_extended_asset = true;
        }
        if uses_re().is_some_and(|pattern| pattern.is_match(line)) {
            if line.contains(ACTION_PATH) {
                scanned.action_calls.push(lineno);
                block_indent = Some(indent);
            }
            continue;
        }

        if block_indent.is_some() {
            for (key, expected) in [
                ("version", "${{ env.PAGEFIND_VERSION }}"),
                ("sha256", "${{ env.PAGEFIND_SHA256 }}"),
            ] {
                if let Some(value) = yaml_scalar(trimmed, key)
                    && value != expected
                {
                    scanned.bad_bindings.push((lineno, line.to_string()));
                }
            }
        }
    }
    scanned
}

/// 从 `KEY: "value"` / `KEY: value` 里取值。
///
/// 只认 YAML 的 `键: 值` 写法；取到的值会去掉包围引号。
#[must_use]
pub fn yaml_scalar(line: &str, key: &str) -> Option<String> {
    let trimmed = line.trim_start().trim_start_matches("- ").trim_start();
    let rest = trimmed.strip_prefix(key)?;
    let rest = rest.strip_prefix(':')?;
    let value = rest.trim();
    let value = value.trim_matches('"').trim_matches('\'');
    if value.is_empty() {
        return None;
    }
    Some(value.to_string())
}

/// 64 位小写 hex。
#[must_use]
pub fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// `pagefind_extended-v<X>-…`（只匹配数字开头的字面版本）。
fn asset_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"pagefind_extended-v([0-9][0-9A-Za-z.\-]*)-").ok())
        .as_ref()
}

/// `tool: pagefind` / `tool: "pagefind@1.6.0"`
fn tool_pagefind_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r#"(?i)^\s*tool:\s*["']?pagefind"#).ok())
        .as_ref()
}

/// `uses:` 行。
fn uses_re() -> Option<&'static Regex> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\s*(-\s*)?uses:").ok())
        .as_ref()
}

/// 收集 `<root>/.github/workflows/*.yml|*.yaml`（不递归）。
fn collect_workflows(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() && has_yaml_extension(&path) {
            out.push(path);
        }
    }
}

/// 递归收集 `<root>/.github/actions/**/*.yml|*.yaml`。
fn collect_actions(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), Error> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in walkdir::WalkDir::new(dir) {
        let entry = entry.map_err(|error| Error::Other(format!("遍历 actions 失败：{error}")))?;
        if entry.file_type().is_file() && has_yaml_extension(entry.path()) {
            out.push(entry.into_path());
        }
    }
    Ok(())
}

/// 是否 yaml 文件。
fn has_yaml_extension(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext == "yml" || ext == "yaml")
}

/// 相对 `root` 的 posix 路径。
fn relative_posix(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// 在 `templates/` 下找 `now()` 调用，返回（相对 posix 路径, 行号）。
///
/// 只认字面 `now()`：Tera 里它是唯一的内建"取当前时刻"入口，且必须带括号调用。
/// 顺带跳过注释行（`{# … #}` 与 `<!-- … -->`），否则解释"不要用 now()"的注释自己会红。
fn scan_now_calls(templates: &Path) -> Result<Vec<(String, u32)>, String> {
    let mut hits = Vec::new();
    let mut stack = vec![templates.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .map_err(|error| format!("读 {} 失败: {error}", dir.display()))?;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().and_then(|ext| ext.to_str()) != Some("html") {
                continue;
            }
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("读 {} 失败: {error}", path.display()))?;
            let label = path
                .strip_prefix(templates)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            for (index, line) in text.lines().enumerate() {
                let trimmed = line.trim_start();
                if trimmed.starts_with("{#") || trimmed.starts_with("<!--") {
                    continue;
                }
                if line.contains("now()") {
                    hits.push((
                        format!("templates/{label}"),
                        u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX),
                    ));
                }
            }
        }
    }
    hits.sort();
    Ok(hits)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGES: &str = r#"
env:
  ZOLA_VERSION: "0.23.6"
  PAGEFIND_VERSION: "1.6.0"
  PAGEFIND_SHA256: "20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b07"
jobs:
  build:
    steps:
      - name: 安装 Pagefind
        uses: ./.github/actions/install-pagefind
        with:
          version: ${{ env.PAGEFIND_VERSION }}
          sha256: ${{ env.PAGEFIND_SHA256 }}
"#;

    const GATES: &str = r#"
env:
  PAGEFIND_VERSION: "1.6.0"
  PAGEFIND_SHA256: "20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b07"
jobs:
  gates:
    steps:
      - name: 安装 Pagefind（extended）
        if: matrix.id == 'browser'
        uses: ./.github/actions/install-pagefind
        with:
          version: ${{ env.PAGEFIND_VERSION }}
          sha256: ${{ env.PAGEFIND_SHA256 }}
"#;

    const ACTION: &str = r#"
inputs:
  version:
    required: true
runs:
  using: composite
  steps:
    - shell: bash
      env:
        PAGEFIND_VERSION_INPUT: ${{ inputs.version }}
      run: |
        asset="pagefind_extended-v${PAGEFIND_VERSION_INPUT}-x86_64-unknown-linux-musl.tar.gz"
"#;

    #[test]
    fn scans_both_pins_and_action_call() {
        let scanned = scan_text(PAGES);
        assert_eq!(scanned.version.as_deref(), Some("1.6.0"));
        assert_eq!(
            scanned.sha256.as_deref(),
            Some("20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b07")
        );
        assert_eq!(scanned.action_calls, vec![10]);
        assert_eq!(scanned.bad_bindings, Vec::<(u32, String)>::new());
        assert_eq!(scanned.tool_lines, Vec::<u32>::new());
    }

    /// T-24：模板里的 `now()` 必须被抓出来；只解释它的注释不该误报。
    #[test]
    fn now_calls_are_flagged_but_comments_are_not() {
        let dir = std::env::temp_dir().join(format!("sep-now-{}", std::process::id()));
        let nested = dir.join("partials");
        std::fs::create_dir_all(&nested).expect("建目录");
        std::fs::write(
            dir.join("page.html"),
            "{# 不要写 now()：时间戳进产物会破坏可复现性 #}\n<html>{{ now() }}</html>\n",
        )
        .expect("写模板");
        std::fs::write(nested.join("foot.html"), "<p>{{ now() | date }}</p>\n").expect("写子模板");
        // 非 .html 文件不参与（比如说明文档）。
        std::fs::write(dir.join("notes.md"), "now() 只是举例\n").expect("写 md");

        let hits = scan_now_calls(&dir).expect("扫描");
        let files: Vec<&str> = hits.iter().map(|(file, _)| file.as_str()).collect();
        assert_eq!(
            files,
            vec!["templates/page.html", "templates/partials/foot.html"],
            "{hits:?}"
        );
        assert_eq!(hits[0].1, 2, "注释行不该命中，报的是第 2 行");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn composite_action_must_name_the_extended_asset() {
        let good = scan_text(ACTION);
        assert!(
            good.has_extended_asset,
            "ACTION 里应有 pagefind_extended- 字面量"
        );
        assert!(!scan_text("run: pagefind --site public\n").has_extended_asset);
    }

    #[test]
    fn no_literal_asset_version_in_composite_action() {
        // action 里的资产名用 shell 变量拼，没有字面版本 → ③ 在这份文件上是空转，
        // 由 `with:` 绑定检查兜底。这条测试钉住"不要为了好看把版本写死进 action"。
        let scanned = scan_text(ACTION);
        assert_eq!(scanned.asset_versions, Vec::<String>::new());
        assert_eq!(scanned.action_calls, Vec::<u32>::new());
    }

    #[test]
    fn detects_hardcoded_binding() {
        let text = "\
      - uses: ./.github/actions/install-pagefind
        with:
          version: 1.5.0
          sha256: ${{ env.PAGEFIND_SHA256 }}
";
        let scanned = scan_text(text);
        assert_eq!(scanned.bad_bindings.len(), 1);
        assert!(scanned.bad_bindings[0].1.contains("version: 1.5.0"));
    }

    #[test]
    fn detects_install_action_pagefind() {
        let scanned = scan_text(
            "      - uses: taiki-e/install-action@abc\n        with:\n          tool: pagefind@1.6.0\n",
        );
        assert_eq!(scanned.tool_lines, vec![3]);
    }

    #[test]
    fn detects_literal_asset_version() {
        let scanned = scan_text(
            "          asset=\"pagefind_extended-v1.5.0-x86_64-unknown-linux-musl.tar.gz\"\n",
        );
        assert_eq!(scanned.asset_versions, vec!["1.5.0".to_string()]);
    }

    #[test]
    fn sha256_shape_is_strict_lowercase_hex() {
        assert!(is_sha256_hex(
            "20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b07"
        ));
        assert!(!is_sha256_hex(
            "20A992FD64AF2EE4FBF39B99245A1135303B6813F79AF7AC72A5E27247919B07"
        ));
        assert!(!is_sha256_hex("20a992fd"));
        assert!(!is_sha256_hex(
            "20a992fd64af2ee4fbf39b99245a1135303b6813f79af7ac72a5e27247919b0g"
        ));
    }

    #[test]
    fn yaml_scalar_is_not_greedy_about_prefixes() {
        assert_eq!(
            yaml_scalar("  PAGEFIND_VERSION: \"1.6.0\"", VERSION_KEY).as_deref(),
            Some("1.6.0")
        );
        assert_eq!(
            yaml_scalar("  PAGEFIND_VERSION: 1.6.0", VERSION_KEY).as_deref(),
            Some("1.6.0")
        );
        assert_eq!(
            yaml_scalar("  PAGEFIND_VERSION: ${{ x }}", VERSION_KEY).as_deref(),
            Some("${{ x }}")
        );
        assert_eq!(
            yaml_scalar("  PAGEFIND_VERSION_X: \"9\"", VERSION_KEY),
            None
        );
        assert_eq!(yaml_scalar("  ZOLA_VERSION: \"0.23.6\"", VERSION_KEY), None);
        assert_eq!(yaml_scalar("  PAGEFIND_VERSION:", VERSION_KEY), None);
    }

    #[test]
    fn check_reports_drift_on_a_synthetic_tree() {
        let root = scratch_dir("drift");
        let workflows = root.join(".github/workflows");
        std::fs::create_dir_all(&workflows).expect("建 workflows");
        std::fs::write(workflows.join("pages.yml"), PAGES).expect("写 pages");
        std::fs::write(
            workflows.join("gates.yml"),
            GATES.replace("\"1.6.0\"", "\"1.7.0\""),
        )
        .expect("写 gates");

        let report = check(&root).expect("检查应能跑");
        assert!(report.has_errors());
        let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
        assert!(
            messages
                .iter()
                .any(|m| m.contains("PAGEFIND_VERSION 取值不一致")),
            "{messages:?}"
        );
        assert!(report.version.is_none());
    }

    #[test]
    fn check_passes_on_a_consistent_tree() {
        let root = scratch_dir("clean");
        let workflows = root.join(".github/workflows");
        let actions = root.join(".github/actions/install-pagefind");
        std::fs::create_dir_all(&workflows).expect("建 workflows");
        std::fs::create_dir_all(&actions).expect("建 actions");
        std::fs::write(workflows.join("pages.yml"), PAGES).expect("写 pages");
        std::fs::write(workflows.join("gates.yml"), GATES).expect("写 gates");
        std::fs::write(actions.join("action.yml"), ACTION).expect("写 action");

        let report = check(&root).expect("检查应能跑");
        assert!(!report.has_errors(), "{:?}", report.findings);
        assert_eq!(report.version.as_deref(), Some("1.6.0"));
        assert_eq!(report.files.len(), 3);
    }

    #[test]
    fn check_flags_missing_pins() {
        let root = scratch_dir("missing");
        let workflows = root.join(".github/workflows");
        std::fs::create_dir_all(&workflows).expect("建 workflows");
        std::fs::write(workflows.join("pages.yml"), "name: x\non: push\n").expect("写");
        let report = check(&root).expect("检查应能跑");
        assert!(report.has_errors());
        let messages: Vec<&str> = report.findings.iter().map(|f| f.message.as_str()).collect();
        assert!(
            messages
                .iter()
                .any(|m| m.contains("没有任何文件声明 PAGEFIND_VERSION"))
        );
        assert!(
            messages
                .iter()
                .any(|m| m.contains("没有任何文件声明 PAGEFIND_SHA256"))
        );
    }

    fn scratch_dir(tag: &str) -> PathBuf {
        let base = std::env::temp_dir().join(format!(
            "sepctl-vendor-pins-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&base).expect("建临时目录");
        base
    }
}
