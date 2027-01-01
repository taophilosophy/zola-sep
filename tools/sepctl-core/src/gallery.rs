//! `gallery-check`：官方主题画廊的收录条件自检（specs/086 T-32）。
//!
//! ## 为什么把这件事做进工具而不是写成清单
//!
//! 官方画廊（`getzola/themes`）的 `generate_docs.py` 在 CI 里对每个主题做四项硬检查，
//! 任何一项不过，主题就从画廊消失——但**消失是静默的**：本仓的 CI 全绿、部署正常，
//! 只有去翻画廊页面才发现"我们不在列表里了"。写成 README 清单要靠人记得跑；
//! 做成子命令挂到发布流程上，才是每次发版都会执行的事实。
//!
//! ## 四项检查（与官方口径对齐）
//!
//! 1. **README.md 存在**——画廊取它的开头作为主题简介。
//! 2. **screenshot.png 恰好 2000×1000**——官方要求 2:1，尺寸不符会被裁或拒收。
//!    这里直接读 PNG 的 IHDR（前 33 字节），不必依赖图像库。
//! 3. **`theme.toml` 必需字段**：`name`／`description`／`license`／`homepage`／
//!    `min_version`；另建议 `tags`／`demo`／`[author]`（缺了不致命但画廊页面会很空）。
//! 4. **`zola.toml` 与 `config.toml` 至少有一个**，且 `min_version` 指定的 Zola
//!    能构建演示站——第 4 条的后半段由 `sepctl site build` 本身覆盖（发布流程先跑它）。
//!
//! 明确不做：把"构建成功"再实现一遍。重复实现一遍只会多一个可能撒谎的地方。

use crate::Error;
use crate::format::Finding;
use std::path::Path;

/// 官方要求的截图尺寸。
pub const SCREENSHOT_WIDTH: u32 = 2000;
/// 官方要求的截图高度。
pub const SCREENSHOT_HEIGHT: u32 = 1000;

/// 一次检查的结果。
#[derive(Debug, Clone, Default)]
pub struct Report {
    /// 截图实际尺寸（读到时）。
    pub screenshot: Option<(u32, u32)>,
    /// 诊断。
    pub findings: Vec<Finding>,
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

/// `theme.toml` 的必需字段（官方 `generate_docs.py` 的判据）。
pub const REQUIRED_THEME_KEYS: &[&str] =
    &["name", "description", "license", "homepage", "min_version"];

/// 建议但非必需的字段（缺了画廊页会显得空）。
pub const SUGGESTED_THEME_KEYS: &[&str] = &["tags", "demo"];

/// 执行画廊合规自检。
///
/// # Errors
///
/// `theme.toml` 无法解析为 TOML 时返回错误。
pub fn check(root: &Path) -> Result<Report, Error> {
    let mut report = Report::default();

    // ① README
    let readme = root.join("README.md");
    match std::fs::metadata(&readme) {
        Ok(meta) if meta.len() > 0 => {}
        Ok(_) => report.findings.push(Finding::error(
            "gallery/readme-empty",
            "README.md 是空文件；画廊取它作为主题简介，空文件等于没有简介",
        )),
        Err(_) => report.findings.push(Finding::error(
            "gallery/readme-missing",
            "缺少 README.md（官方画廊的必需项）",
        )),
    }

    // ② 截图尺寸
    let screenshot = root.join("screenshot.png");
    match std::fs::read(&screenshot) {
        Ok(bytes) => match png_size(&bytes) {
            Some((width, height)) => {
                report.screenshot = Some((width, height));
                if (width, height) != (SCREENSHOT_WIDTH, SCREENSHOT_HEIGHT) {
                    report.findings.push(Finding::error(
                        "gallery/screenshot-size",
                        format!(
                            "screenshot.png 是 {width}×{height}，官方要求 {SCREENSHOT_WIDTH}×{SCREENSHOT_HEIGHT}（2:1）"
                        ),
                    ));
                }
            }
            None => report.findings.push(Finding::error(
                "gallery/screenshot-not-png",
                "screenshot.png 不是可解析的 PNG（读不出 IHDR）",
            )),
        },
        Err(error) => report.findings.push(Finding::error(
            "gallery/screenshot-missing",
            format!("读不到 screenshot.png：{error}（官方画廊的必需项）"),
        )),
    }

    // ③ theme.toml 必需字段
    let theme_path = root.join("theme.toml");
    match std::fs::read_to_string(&theme_path) {
        Ok(text) => {
            let value: toml::Value =
                toml::from_str(&text).map_err(|error| Error::parse(theme_path.display(), error))?;
            let table = value.as_table();
            for key in REQUIRED_THEME_KEYS {
                let present = table.is_some_and(|table| {
                    table.get(*key).is_some_and(|value| match value {
                        toml::Value::String(text) => !text.trim().is_empty(),
                        toml::Value::Array(items) => !items.is_empty(),
                        toml::Value::Table(table) => !table.is_empty(),
                        _ => true,
                    })
                });
                if !present {
                    report.findings.push(Finding::error(
                        format!("gallery/theme-key:{key}"),
                        format!("theme.toml 缺少必需的 `{key}`（官方画廊的必需项）"),
                    ));
                }
            }
            for key in SUGGESTED_THEME_KEYS {
                if table.is_none_or(|table| table.get(*key).is_none()) {
                    report.findings.push(Finding::warn(
                        format!("gallery/theme-suggested:{key}"),
                        format!("theme.toml 没有 `{key}`；画廊页面会少一块内容（非致命）"),
                    ));
                }
            }
            if table.is_none_or(|table| table.get("author").is_none()) {
                report.findings.push(Finding::warn(
                    "gallery/theme-suggested:author",
                    "theme.toml 没有 [author] 表；画廊页面不显示作者",
                ));
            }
        }
        Err(error) => report.findings.push(Finding::error(
            "gallery/theme-missing",
            format!("读不到 theme.toml：{error}"),
        )),
    }

    // ④ 站点配置二选一
    if !root.join("zola.toml").is_file() && !root.join("config.toml").is_file() {
        report.findings.push(Finding::error(
            "gallery/site-config",
            "zola.toml 与 config.toml 都不存在；画廊会用其中一个来构建演示站",
        ));
    }

    Ok(report)
}

/// 从 PNG 字节里读 IHDR 的宽高。
///
/// PNG 的结构是固定的：8 字节签名 + 4 字节长度 + 4 字节 `IHDR` + 4 字节宽 + 4 字节高。
/// 只读这 24 字节即可，不必引入图像解码库——这条检查只关心"是不是宣称的尺寸"，
/// 真正能不能解码由浏览器与截图流水线负责。
#[must_use]
pub fn png_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 {
        return None;
    }
    let signature: &[u8] = b"\x89PNG\r\n\x1a\n";
    let ihdr: &[u8] = b"IHDR";
    if bytes.get(..8) != Some(signature) || bytes.get(12..16) != Some(ihdr) {
        return None;
    }
    let width_bytes: [u8; 4] = bytes.get(16..20)?.try_into().ok()?;
    let height_bytes: [u8; 4] = bytes.get(20..24)?.try_into().ok()?;
    let width = u32::from_be_bytes(width_bytes);
    let height = u32::from_be_bytes(height_bytes);
    Some((width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn png_size_reads_ihdr() {
        // 8 字节签名 + 4 长度 + IHDR + 宽 2000 + 高 1000。
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&2000u32.to_be_bytes());
        bytes.extend_from_slice(&1000u32.to_be_bytes());
        bytes.extend_from_slice(&[8, 6, 0, 0, 0]);
        assert_eq!(png_size(&bytes), Some((2000, 1000)));
    }

    #[test]
    fn png_size_rejects_non_png_and_truncated() {
        assert_eq!(png_size(b"not a png at all, padding"), None);
        assert_eq!(png_size(b"\x89PNG"), None);
        // 签名对但缺 IHDR。
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IDAT");
        bytes.extend_from_slice(&2000u32.to_be_bytes());
        bytes.extend_from_slice(&1000u32.to_be_bytes());
        assert_eq!(png_size(&bytes), None);
    }

    fn scratch(tag: &str) -> std::path::PathBuf {
        let root = std::env::temp_dir().join(format!(
            "sepctl-gallery-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or_default(|delta| delta.as_nanos())
        ));
        std::fs::create_dir_all(&root).expect("建目录");
        root
    }

    #[test]
    fn check_passes_a_complete_theme() {
        let root = scratch("ok");
        std::fs::write(root.join("README.md"), "# Theme\n\n说明。\n").expect("写 README");
        std::fs::write(root.join("zola.toml"), "base_url = \"https://x/\"").expect("写 zola.toml");
        std::fs::write(
            root.join("theme.toml"),
            concat!(
                "name = \"T\"\ndescription = \"D\"\nlicense = \"MIT\"\n",
                "homepage = \"https://x/\"\nmin_version = \"0.23.6\"\n",
                "tags = [\"doc\"]\ndemo = \"https://x/\"\n\n[author]\nname = \"A\"\n",
            ),
        )
        .expect("写 theme.toml");
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&2000u32.to_be_bytes());
        png.extend_from_slice(&1000u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        std::fs::write(root.join("screenshot.png"), &png).expect("写截图");

        let report = check(&root).expect("检查");
        assert!(!report.has_errors(), "{:?}", report.findings);
        assert_eq!(report.screenshot, Some((2000, 1000)));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn wrong_screenshot_size_is_an_error() {
        let root = scratch("size");
        std::fs::write(root.join("README.md"), "# T\n").expect("写");
        std::fs::write(root.join("zola.toml"), "").expect("写");
        std::fs::write(
            root.join("theme.toml"),
            "name = \"T\"\ndescription = \"D\"\nlicense = \"MIT\"\nhomepage = \"https://x/\"\nmin_version = \"0.23.6\"\n",
        )
        .expect("写");
        let mut png = Vec::new();
        png.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        png.extend_from_slice(&13u32.to_be_bytes());
        png.extend_from_slice(b"IHDR");
        png.extend_from_slice(&1600u32.to_be_bytes());
        png.extend_from_slice(&900u32.to_be_bytes());
        png.extend_from_slice(&[8, 6, 0, 0, 0]);
        std::fs::write(root.join("screenshot.png"), &png).expect("写");
        let report = check(&root).expect("检查");
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.code == "gallery/screenshot-size"),
            "{:?}",
            report.findings
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn missing_required_theme_key_is_an_error() {
        let root = scratch("keys");
        std::fs::write(root.join("README.md"), "# T\n").expect("写");
        std::fs::write(root.join("zola.toml"), "").expect("写");
        std::fs::write(
            root.join("theme.toml"),
            "name = \"T\"\ndescription = \"\"\n",
        )
        .expect("写");
        let report = check(&root).expect("检查");
        let codes: Vec<&str> = report
            .findings
            .iter()
            .map(|finding| finding.code.as_str())
            .collect();
        // description 为空串＝缺失；license／homepage／min_version 缺失。
        assert!(
            codes
                .iter()
                .any(|code| code == &"gallery/theme-key:description"),
            "{codes:?}"
        );
        assert!(
            codes
                .iter()
                .any(|code| code == &"gallery/theme-key:license"),
            "{codes:?}"
        );
        assert!(
            codes
                .iter()
                .any(|code| code == &"gallery/theme-key:min_version"),
            "{codes:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
