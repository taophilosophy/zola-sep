//! 产物体积度量与预算。
//!
//! 为什么按桶分而不是只看总量：主题自身的 CSS/JS 只有几十 KB，而 `MathJax` 一家
//! 就 16.8 MB。只报总量的话，往主题里塞 200 KB 脚本也淹没在噪声里；反过来，
//! 只看主题桶也不行——MathJax 升级一次多带 3 MB，同样该有人管。
//!
//! 所有体积都**按产物实测**，不读源文件：`static/` 里有的东西不一定进产物，
//! 产物里也可能有构建期生成的文件（`giallo-*.css`、`pagefind/`）。

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};

/// 各类体积（字节）。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Metrics {
    /// 文件总数。
    pub files: usize,
    /// 产物总字节。
    pub total: u64,
    /// HTML 字节。
    pub html: u64,
    /// 主题 CSS 原始字节。
    pub css: u64,
    /// 主题 CSS gzip 后字节。
    pub css_gzip: u64,
    /// 主题 JS 原始字节。
    pub js: u64,
    /// 主题 JS gzip 后字节。
    pub js_gzip: u64,
    /// 字体字节（woff2/woff/ttf 及 `fonts/` 下的一切）。
    pub fonts: u64,
    /// 图片字节。
    pub images: u64,
    /// `MathJax` 字节（含其 JS、字形、SRE）。
    pub mathjax: u64,
    /// Pagefind 索引字节。
    pub pagefind: u64,
}

impl Metrics {
    /// 以 MB 表示总字节。
    #[must_use]
    pub fn total_mb(&self) -> f64 {
        u64_to_f64(self.total) / 1_048_576.0
    }

    /// 以 MB 表示 `MathJax`。
    #[must_use]
    pub fn mathjax_mb(&self) -> f64 {
        u64_to_f64(self.mathjax) / 1_048_576.0
    }

    /// 以 MB 表示字体。
    #[must_use]
    pub fn fonts_mb(&self) -> f64 {
        u64_to_f64(self.fonts) / 1_048_576.0
    }

    /// 以 KB 表示主题 CSS（gzip）。
    #[must_use]
    pub fn css_gzip_kb(&self) -> f64 {
        u64_to_f64(self.css_gzip) / 1024.0
    }

    /// 以 KB 表示主题 JS（gzip）。
    #[must_use]
    pub fn js_gzip_kb(&self) -> f64 {
        u64_to_f64(self.js_gzip) / 1024.0
    }

    /// 序列化为报告 JSON。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "files": self.files,
            "total_mb": round2(self.total_mb()),
            "html_kb": round2(u64_to_f64(self.html) / 1024.0),
            "css_kb": round2(u64_to_f64(self.css) / 1024.0),
            "css_gzip_kb": round2(self.css_gzip_kb()),
            "js_kb": round2(u64_to_f64(self.js) / 1024.0),
            "js_gzip_kb": round2(self.js_gzip_kb()),
            "fonts_mb": round2(self.fonts_mb()),
            "images_kb": round2(u64_to_f64(self.images) / 1024.0),
            "mathjax_mb": round2(self.mathjax_mb()),
            "pagefind_mb": round2(u64_to_f64(self.pagefind) / 1_048_576.0),
        })
    }
}

/// 把 `u64` 精确转成 `f64`（经十进制字符串解析，结果与标准转换一致且无 `as` 截断）。
fn u64_to_f64(value: u64) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(0.0)
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// 遍历产物，累计各桶。
///
/// # Errors
///
/// 遍历失败或读文件失败时返回错误（读失败会让该文件的 gzip 体积少算，
/// 静默跳过等于给自己一个偏小的数字）。
pub fn collect(root: &Path) -> Result<Metrics, String> {
    let mut metrics = Metrics::default();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = std::fs::read_dir(&dir)
            .map_err(|error| format!("读目录 {} 失败：{error}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|error| format!("遍历 {} 失败：{error}", dir.display()))?;
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|error| format!("取文件类型 {} 失败：{error}", path.display()))?;
            if file_type.is_dir() {
                stack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let size = entry
                .metadata()
                .map_err(|error| format!("取 {} 元数据失败：{error}", path.display()))?
                .len();
            metrics.files = metrics.files.saturating_add(1);
            metrics.total = metrics.total.saturating_add(size);
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            classify(&mut metrics, &path, &relative, size)?;
        }
    }
    Ok(metrics)
}

fn classify(metrics: &mut Metrics, path: &Path, relative: &str, size: u64) -> Result<(), String> {
    // MathJax 与 Pagefind 优先归属：它们内部也有 .js/.css/.woff2，
    // 按扩展名先判会把 16.8 MB 记到"主题 JS"头上。
    if relative.starts_with("mathjax/") || relative.contains("/mathjax/") {
        metrics.mathjax = metrics.mathjax.saturating_add(size);
        return Ok(());
    }
    if relative.starts_with("pagefind/") {
        metrics.pagefind = metrics.pagefind.saturating_add(size);
        return Ok(());
    }
    let extension = path
        .extension()
        .map_or_default(|value| value.to_string_lossy().to_ascii_lowercase());
    match extension.as_str() {
        "html" => metrics.html = metrics.html.saturating_add(size),
        "css" => {
            metrics.css = metrics.css.saturating_add(size);
            metrics.css_gzip = metrics.css_gzip.saturating_add(gzip_len(path)?);
        }
        "js" => {
            metrics.js = metrics.js.saturating_add(size);
            metrics.js_gzip = metrics.js_gzip.saturating_add(gzip_len(path)?);
        }
        "woff2" | "woff" | "ttf" | "otf" => {
            metrics.fonts = metrics.fonts.saturating_add(size);
        }
        "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "svg" => {
            metrics.images = metrics.images.saturating_add(size);
        }
        _ => {}
    }
    Ok(())
}

fn gzip_len(path: &Path) -> Result<u64, String> {
    let bytes =
        std::fs::read(path).map_err(|error| format!("读 {} 失败：{error}", path.display()))?;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    encoder
        .write_all(&bytes)
        .map_err(|error| format!("压缩 {} 失败：{error}", path.display()))?;
    let compressed = encoder
        .finish()
        .map_err(|error| format!("压缩 {} 失败：{error}", path.display()))?;
    Ok(compressed.len() as u64)
}

/// 生成可跨平台比对的文件清单（路径用 posix 分隔符，按路径排序）。
///
/// # Errors
///
/// 遍历失败时返回错误。
pub fn manifest(root: &Path) -> Result<Vec<(String, u64)>, String> {
    let mut entries: Vec<(String, u64)> = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)
            .map_err(|error| format!("读目录 {} 失败：{error}", dir.display()))?
        {
            let entry = entry.map_err(|error| format!("遍历 {} 失败：{error}", dir.display()))?;
            let path = entry.path();
            let file_type = entry
                .file_type()
                .map_err(|error| format!("取文件类型 {} 失败：{error}", path.display()))?;
            if file_type.is_dir() {
                stack.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }
            let size = entry
                .metadata()
                .map_err(|error| format!("取 {} 元数据失败：{error}", path.display()))?
                .len();
            let relative = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            // 索引与 sitemap 每次构建的字节数都可能不同（时间戳、并发写入顺序），
            // 放进清单会让跨平台比对永远有差异。
            if relative.starts_with("pagefind/") || relative == "sitemap.xml" {
                continue;
            }
            entries.push((relative, size));
        }
    }
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(entries)
}

/// 预算表（`budgets.toml`）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct Budgets {
    /// 预算项。
    #[serde(default)]
    pub budgets: BudgetItems,
}

/// 各预算项；`None` 表示该项暂不判定（例如依赖后续改动的关键 CSS）。
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct BudgetItems {
    /// 主题 JS（gzip，KB）上限。
    pub js_gzip_kb: Option<f64>,
    /// 主题 CSS（gzip，KB）上限。
    pub css_gzip_kb: Option<f64>,
    /// 关键路径 CSS（gzip，KB）上限。
    pub critical_css_gzip_kb: Option<f64>,
    /// 字体（MB）上限。
    pub fonts_mb: Option<f64>,
    /// MathJax（MB）上限。
    pub mathjax_mb: Option<f64>,
    /// 产物总量（MB）上限。
    pub total_mb: Option<f64>,
}

/// 一条超预算项。
#[derive(Debug, Clone, PartialEq)]
pub struct Violation {
    /// 项名。
    pub key: &'static str,
    /// 实测值。
    pub actual: f64,
    /// 预算值。
    pub limit: f64,
    /// 单位。
    pub unit: &'static str,
}

impl Violation {
    /// 人读消息。
    #[must_use]
    pub fn message(&self) -> String {
        format!(
            "{} 超预算：{:.2} {} > {:.2} {}",
            self.key, self.actual, self.unit, self.limit, self.unit
        )
    }
}

/// 逐项比对预算。
#[must_use]
pub fn check(metrics: &Metrics, budgets: &BudgetItems) -> Vec<Violation> {
    let mut violations = Vec::new();
    let mut push = |key: &'static str, actual: f64, limit: Option<f64>, unit: &'static str| {
        if let Some(limit) = limit
            && actual > limit
        {
            violations.push(Violation {
                key,
                actual,
                limit,
                unit,
            });
        }
    };
    push("js_gzip_kb", metrics.js_gzip_kb(), budgets.js_gzip_kb, "KB");
    push(
        "css_gzip_kb",
        metrics.css_gzip_kb(),
        budgets.css_gzip_kb,
        "KB",
    );
    push("fonts_mb", metrics.fonts_mb(), budgets.fonts_mb, "MB");
    push("mathjax_mb", metrics.mathjax_mb(), budgets.mathjax_mb, "MB");
    push("total_mb", metrics.total_mb(), budgets.total_mb, "MB");
    // critical_css_gzip_kb 由调用方在拆分 fonts.css 之后填入实测值再判。
    violations
}

/// 从 TOML 文本解析预算表。
///
/// # Errors
///
/// TOML 非法时返回错误。
pub fn parse(text: &str) -> Result<Budgets, String> {
    toml::from_str(text).map_err(|error| format!("budgets.toml 解析失败：{error}"))
}

/// 读取预算文件。
///
/// # Errors
///
/// 读不到或解析失败时返回错误。
pub fn load(path: &Path) -> Result<Budgets, String> {
    let text = std::fs::read_to_string(path)
        .map_err(|error| format!("读不到 {}：{error}", path.display()))?;
    parse(&text)
}

/// 产物清单文件的默认名（给 CI 的跨平台比对用）。
#[must_use]
pub fn default_manifest_path() -> PathBuf {
    PathBuf::from("reports/manifest.json")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn budgets_parse_and_detect_overflow() {
        let budgets = parse(
            "[budgets]\njs_gzip_kb = 60\ncss_gzip_kb = 70\nfonts_mb = 5.5\nmathjax_mb = 17.0\ntotal_mb = 24.0\n",
        )
        .expect("解析");
        let metrics = Metrics {
            js_gzip: 61 * 1024,
            fonts: 5 * 1_048_576,
            ..Metrics::default()
        };
        let violations = check(&metrics, &budgets.budgets);
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].key, "js_gzip_kb");
        assert!(violations[0].message().contains("超预算"));
    }

    #[test]
    fn missing_budget_means_not_judged() {
        let budgets = parse("[budgets]\ntotal_mb = 1.0\n").expect("解析");
        let metrics = Metrics {
            files: 0,
            total: 10 * 1_048_576,
            html: 0,
            css: 0,
            css_gzip: 0,
            js: 0,
            js_gzip: 0,
            fonts: 0,
            images: 0,
            mathjax: 0,
            pagefind: 0,
        };
        assert_eq!(check(&metrics, &budgets.budgets).len(), 1);
    }

    #[test]
    fn equal_to_budget_passes() {
        let budgets = parse("[budgets]\ntotal_mb = 23.08\n").expect("解析");
        let metrics = Metrics {
            files: 0,
            total: 24_201_133,
            html: 0,
            css: 0,
            css_gzip: 0,
            js: 0,
            js_gzip: 0,
            fonts: 0,
            images: 0,
            mathjax: 0,
            pagefind: 0,
        };
        assert_eq!(check(&metrics, &budgets.budgets), Vec::<Violation>::new());
    }
}
