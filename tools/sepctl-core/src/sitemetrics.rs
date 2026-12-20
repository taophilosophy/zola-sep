//! 站点内容级体积指标（原壳仓 `sep-site-tools metrics` 能力迁入主题 `sepctl`）。
//!
//! 与主题 `sepctl metrics`（主题/产物桶）不同：本命令计算站点内容级指标
//! （HTML p95、最大页、字体子集、MathJax/SRE gzip 等）并读 `--budgets` 的
//! 阈值文件；阈值不写死在 Rust 里。输出写 `<public>/metrics.json`。

use flate2::write::GzEncoder;
use flate2::Compression;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Clone)]
enum Metric {
    Int(u64),
    Float(f64),
    Str(String),
}

impl Metric {
    fn as_f64(&self) -> f64 {
        match self {
            Metric::Int(v) => *v as f64,
            Metric::Float(v) => *v,
            Metric::Str(_) => 0.0,
        }
    }

    /// Python `repr` 风格：浮点至少带一位小数（0.0 不写成 0）。
    fn render(&self) -> String {
        match self {
            Metric::Int(v) => v.to_string(),
            Metric::Float(v) => render_float(*v),
            Metric::Str(s) => s.clone(),
        }
    }
}

fn render_float(v: f64) -> String {
    let s = format!("{v}");
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{s}.0")
    }
}

fn kb(size: u64) -> f64 {
    round1(size as f64 / 1024.0)
}

fn mb(size: u64) -> f64 {
    round1(size as f64 / 1048576.0)
}

/// Python `round(x, 1)`：十进制一位，中点取偶。
fn round1(v: f64) -> f64 {
    (v * 10.0).round_ties_even() / 10.0
}

fn percentille(mut values: Vec<u64>, ratio: f64) -> u64 {
    if values.is_empty() {
        return 0;
    }
    values.sort_unstable();
    let index = ((values.len() as f64 * ratio) as usize).min(values.len() - 1);
    values[index]
}

fn gzip_size(path: &Path) -> Result<u64, String> {
    let data = fs::read(path).map_err(|e| format!("读取失败 {}: {e}", path.display()))?;
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    enc.write_all(&data)
        .map_err(|e| format!("gzip 失败 {}: {e}", path.display()))?;
    let out = enc
        .finish()
        .map_err(|e| format!("gzip 失败 {}: {e}", path.display()))?;
    Ok(out.len() as u64)
}

/// 递归遍历全部文件；遇符号链接即报错（产物中出现符号链接属异常）。
fn walk_all(root: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    walk_inner(root, &mut files)?;
    Ok(files)
}

fn walk_inner(dir: &Path, files: &mut Vec<PathBuf>) -> Result<(), String> {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .map_err(|e| format!("读取目录失败 {}: {e}", dir.display()))?
        .collect::<Result<_, _>>()
        .map_err(|e| format!("读取目录项失败 {}: {e}", dir.display()))?;
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)
            .map_err(|e| format!("stat 失败 {}: {e}", path.display()))?;
        if meta.file_type().is_symlink() {
            return Err(format!("产物含符号链接: {}", path.display()));
        }
        if meta.is_dir() {
            walk_inner(&path, files)?;
        } else {
            files.push(path);
        }
    }
    Ok(())
}

/// 读取站点预算文件（`[budgets]` 表，`键 = 数值` 行）。
pub fn load_limits(path: &Path) -> Result<Vec<(String, f64)>, String> {
    let text =
        fs::read_to_string(path).map_err(|e| format!("读取预算表失败 {}: {e}", path.display()))?;
    let mut out: Vec<(String, f64)> = Vec::new();
    for line in text.lines() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('[') {
            continue;
        }
        let Some((key, raw)) = trimmed.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let raw = raw.trim();
        let value = raw
            .parse::<f64>()
            .map_err(|e| format!("预算表 {} 的 {key} 不是数值: {e}", path.display()))?;
        out.push((key.to_string(), value));
    }
    Ok(out)
}

/// `dir` 下匹配 `*.<ext>` 的一层文件，按文件名排序。
fn glob_sorted(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == ext))
        .collect();
    out.sort();
    out
}

pub struct SiteMetricsReport {
    pub ok: bool,
    pub json: String,
    pub rows: Vec<(String, String)>,
    pub failures: Vec<String>,
}

pub fn run(public: &Path, theme: &Path, budgets: &Path) -> Result<SiteMetricsReport, String> {
    if !public.is_dir() {
        return Err(format!("缺少产物目录: {}", public.display()));
    }
    let limits = load_limits(budgets)?;
    let files = walk_all(public)?;
    let html: Vec<&PathBuf> = files
        .iter()
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e == std::ffi::OsStr::new("html"))
        })
        .collect();
    if html.is_empty() {
        return Err("没有 HTML 产物".to_string());
    }

    let total: u64 = files
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();
    let html_total: u64 = html
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .sum();
    let mut en_sizes = Vec::new();
    let mut other_sizes = Vec::new();
    for p in &html {
        let rel = p
            .strip_prefix(public)
            .map_err(|e| format!("路径不在产物目录内 {}: {e}", p.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let size = fs::metadata(p).map(|m| m.len()).unwrap_or(0);
        if rel.starts_with("en/") {
            en_sizes.push(size);
        } else {
            other_sizes.push(size);
        }
    }
    let max_html = html
        .iter()
        .map(|p| fs::metadata(p).map(|m| m.len()).unwrap_or(0))
        .max()
        .unwrap_or(0);

    // 主题源目录口径（与原 Node 版一致）：CSS/JS/MathJax 从 themes/<theme>/static 统计。
    let theme_static = theme.join("static");
    let css_dir = theme_static.join("css");
    let js_dir = theme_static.join("js");
    let css_files = glob_sorted(&css_dir, "css");
    let js_files = glob_sorted(&js_dir, "js");
    let fonts_css = if css_dir.join("fonts.css").is_file() {
        vec![css_dir.join("fonts.css")]
    } else {
        Vec::new()
    };
    let mathjax_file = theme_static.join("mathjax").join("tex-svg.js");
    let sre_worker = theme_static
        .join("mathjax")
        .join("sre")
        .join("speech-worker.js");
    // MathJax 4 的动态字形分片（自托管）：整包体积计入预算。
    let font_pkg = theme_static
        .join("mathjax")
        .join("fonts")
        .join("mathjax-newcm-font");
    let mut font_files: Vec<PathBuf> = Vec::new();
    if font_pkg.is_dir() {
        for name in ["package.json", "svg.js"] {
            font_files.push(font_pkg.join(name));
        }
        font_files.extend(glob_sorted(&font_pkg.join("svg").join("dynamic"), "js"));
    }
    font_files.retain(|p| p.is_file());

    let sum_gzip = |paths: &[PathBuf]| -> Result<u64, String> {
        let mut total = 0;
        for p in paths {
            total += gzip_size(p)?;
        }
        Ok(total)
    };
    let mathjax_gzip = if mathjax_file.is_file() {
        gzip_size(&mathjax_file)?
    } else {
        0
    };
    let sre_gzip = if sre_worker.is_file() {
        gzip_size(&sre_worker)?
    } else {
        0
    };

    let mut metrics: Vec<(&str, Metric)> = vec![
        ("public_mb", Metric::Float(mb(total))),
        ("html_mb", Metric::Float(mb(html_total))),
        ("html_count", Metric::Int(html.len() as u64)),
        ("en_p95_kb", Metric::Float(kb(percentille(en_sizes, 0.95)))),
        (
            "other_p95_kb",
            Metric::Float(kb(percentille(other_sizes, 0.95))),
        ),
        ("max_html_kb", Metric::Float(kb(max_html))),
        (
            "fonts_css_gzip_kb",
            Metric::Float(kb(sum_gzip(&fonts_css)?)),
        ),
        ("css_gzip_kb", Metric::Float(kb(sum_gzip(&css_files)?))),
        ("js_gzip_kb", Metric::Float(kb(sum_gzip(&js_files)?))),
        ("mathjax_gzip_kb", Metric::Float(kb(mathjax_gzip))),
        (
            "mathjax_fonts_gzip_kb",
            Metric::Float(kb(sum_gzip(&font_files)?)),
        ),
        ("sre_worker_gzip_kb", Metric::Float(kb(sre_gzip))),
    ];

    let theme_toml = theme.join("theme.toml");
    if theme_toml.is_file() {
        let text = fs::read_to_string(&theme_toml)
            .map_err(|e| format!("读取失败 {}: {e}", theme_toml.display()))?;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("name =") {
                let name = rest.trim().trim_matches('"');
                metrics.push(("theme_name", Metric::Str(name.to_string())));
                break;
            }
        }
    }

    let failures: Vec<String> = limits
        .iter()
        .filter_map(|(key, limit)| {
            let metric = metrics
                .iter()
                .find(|(k, _)| *k == key.as_str())
                .map(|(_, v)| v)?;
            (metric.as_f64() > *limit).then(|| format!("{key}={} 超过 {limit}", metric.render()))
        })
        .collect();

    let json = metrics_json(&metrics);
    fs::write(public.join("metrics.json"), json.as_bytes())
        .map_err(|e| format!("写入 metrics.json 失败: {e}"))?;
    let rows: Vec<(String, String)> = metrics
        .iter()
        .map(|(k, v)| (k.to_string(), v.render()))
        .collect();
    Ok(SiteMetricsReport {
        ok: failures.is_empty(),
        json,
        rows,
        failures,
    })
}

/// Python `json.dumps(metrics, ensure_ascii=False, indent=2)` 的等价输出（键序保持插入序）。
fn metrics_json(metrics: &[(&str, Metric)]) -> String {
    let mut out = String::from("{\n");
    for (i, (key, value)) in metrics.iter().enumerate() {
        out.push_str("  ");
        out.push_str(&json_string(key));
        out.push_str(": ");
        match value {
            Metric::Int(v) => out.push_str(&v.to_string()),
            Metric::Float(v) => out.push_str(&render_float(*v)),
            Metric::Str(s) => out.push_str(&json_string(s)),
        }
        if i + 1 != metrics.len() {
            out.push(',');
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

fn json_string(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentille_matches_python() {
        assert_eq!(percentille(vec![], 0.95), 0);
        assert_eq!(percentille((1..=100).collect(), 0.95), 96);
        assert_eq!(percentille(vec![7], 0.95), 7);
        assert_eq!(percentille(vec![3, 1, 2], 0.5), 2);
    }

    #[test]
    fn float_render_matches_python_repr() {
        assert_eq!(render_float(336.5), "336.5");
        assert_eq!(render_float(0.0), "0.0");
        assert_eq!(render_float(2468.2), "2468.2");
    }

    #[test]
    fn load_limits_reads_numbers() {
        let path = std::env::temp_dir().join(format!(
            "sepctl-limits-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        fs::write(
            &path,
            "# c\n[budgets]\npublic_mb = 900.0\nmax_html_kb = 2500\n",
        )
        .expect("写预算");
        let limits = load_limits(&path).expect("读预算");
        assert_eq!(limits.len(), 2);
        assert_eq!(limits[0].0, "public_mb");
        assert_eq!(limits[0].1, 900.0);
        let _ = fs::remove_file(&path);
    }
}
