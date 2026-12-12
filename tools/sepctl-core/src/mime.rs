//! 静态服务器的 MIME 表（ARCH §4.2-2）。
//!
//! 用手写表而不是 `mime_guess`：后者带一整张上千条的映射表，编译期与体积都不划算，
//! 而静态站点只会出现十几种扩展名。表的覆盖面就是"我们承诺能正确声明"的范围——
//! 表里没有的扩展名一律 `application/octet-stream`，并且**必须**被记进
//! `report.server.mime_fallbacks`：字体 `woff2` 若以 `octet-stream` 落地，浏览器会
//! 拒绝应用 `@font-face`，页面静默回退字形，是最难发现的一类缺陷。

/// 扩展名 → Content-Type。扩展名一律小写、不带点。
pub const MIME_TABLE: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("htm", "text/html; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("mjs", "text/javascript; charset=utf-8"),
    ("json", "application/json; charset=utf-8"),
    ("xml", "application/xml; charset=utf-8"),
    ("txt", "text/plain; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    ("ico", "image/x-icon"),
    ("woff2", "font/woff2"),
    ("woff", "font/woff"),
    ("ttf", "font/ttf"),
    ("otf", "font/otf"),
    ("vtt", "text/vtt; charset=utf-8"),
    ("wasm", "application/wasm"),
    ("map", "application/json; charset=utf-8"),
    ("webmanifest", "application/manifest+json"),
];

/// 未知扩展名时的兜底类型。
pub const FALLBACK_MIME: &str = "application/octet-stream";

/// 查 MIME。
///
/// 返回 `(content_type, is_fallback)`：`is_fallback == true` 时调用方必须把路径
/// 记入 `mime_fallbacks`（这是"字体/wasm MIME 正确性"的可观测指标）。
#[must_use]
pub fn content_type(path: &str) -> (&'static str, bool) {
    let extension = std::path::Path::new(path)
        .extension()
        .map(|value| value.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if extension.is_empty() {
        return (FALLBACK_MIME, true);
    }
    for (name, mime) in MIME_TABLE {
        if *name == extension {
            return (mime, false);
        }
    }
    (FALLBACK_MIME, true)
}

/// 已知扩展名清单（供测试与文档使用）。
#[must_use]
pub fn known_extensions() -> Vec<&'static str> {
    MIME_TABLE.iter().map(|(name, _)| *name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fonts_and_wasm_are_explicit() {
        assert_eq!(content_type("/fonts/a.woff2"), ("font/woff2", false));
        assert_eq!(content_type("a.woff"), ("font/woff", false));
        assert_eq!(
            content_type("pagefind/pagefind.wasm"),
            ("application/wasm", false)
        );
        assert_eq!(
            content_type("js/theme.js"),
            ("text/javascript; charset=utf-8", false)
        );
        assert_eq!(
            content_type("js/theme.mjs"),
            ("text/javascript; charset=utf-8", false)
        );
    }

    #[test]
    fn unknown_extension_is_a_fallback() {
        assert_eq!(content_type("a.unknownext"), (FALLBACK_MIME, true));
        assert_eq!(content_type("LICENSE"), (FALLBACK_MIME, true));
        // `.txt` 是已知的：`*.LICENSE.txt` 这类文件不该算 fallback。
        assert_eq!(
            content_type("medium-zoom.LICENSE.txt"),
            ("text/plain; charset=utf-8", false)
        );
    }

    #[test]
    fn extension_lookup_is_case_insensitive() {
        assert_eq!(content_type("A.WOFF2").0, "font/woff2");
        assert_eq!(content_type("a.CSS").0, "text/css; charset=utf-8");
    }

    #[test]
    fn table_has_no_duplicates() {
        let extensions = known_extensions();
        let mut sorted = extensions.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), extensions.len(), "MIME 表里有重复扩展名");
    }
}
