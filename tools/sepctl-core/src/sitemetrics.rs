//! 站点内容级体积指标（原壳仓 `sep-site-tools metrics` 能力迁入主题 `sepctl`）。
//!
//! 与主题 `sepctl metrics`（主题/产物桶）不同：本命令计算站点内容级指标
//! （HTML p95、最大页、字体子集、MathJax/SRE gzip 等）并读 `--budgets` 的
//! 阈值文件；阈值不写死在 Rust 里。
//!
//! ## 为什么不写 `public/metrics.json`
//!
//! `public/` 不是"工作目录"，而是**原样上传的部署产物**：旧实现把指标写到
//! `public/metrics.json`，等于把内部体积指标发布成 `https://<site>/metrics.json`
//! （实测线上该 URL 返回 200）。指标是构建期数据，只应留在仓库内并被忽略
//! （CLI 默认 `reports/metrics.json`，`reports/` 已在 `.gitignore` 中）。
//! 因此 `run` 的输出路径由调用方经 `out` 显式给出，**默认不写任何文件**；
//! 同时拒绝落在 `public/` 内的输出路径，防止再次把指标带进公开面。

use flate2::Compression;
use flate2::write::GzEncoder;
use std::ffi::OsString;
use std::fmt::Write as _;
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
            Metric::Int(v) => u64_to_f64(*v),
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

/// 把 `u64` 精确转成 `f64`（经十进制字符串解析，结果与标准转换一致且无 `as` 截断）。
fn u64_to_f64(value: u64) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(0.0)
}

/// 把 `f64` 截断成 `usize`，语义与 Rust 的饱和 `as` 转换一致（NaN／负数 → 0，溢出 → 上限）。
fn f64_to_usize(value: f64) -> usize {
    let truncated = value.trunc();
    if !truncated.is_finite() || truncated <= 0.0 {
        return 0;
    }
    format!("{truncated:.0}")
        .parse::<usize>()
        .unwrap_or(usize::MAX)
}

fn kb(size: u64) -> f64 {
    round1(u64_to_f64(size) / 1024.0)
}

fn mb(size: u64) -> f64 {
    round1(u64_to_f64(size) / 1_048_576.0)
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
    let len = values.len();
    let scaled = u64_to_f64(u64::try_from(len).unwrap_or(u64::MAX)) * ratio;
    let index = f64_to_usize(scaled).min(len.saturating_sub(1));
    values.get(index).copied().unwrap_or(0)
}

/// 读一个文件并把换行统一成 LF。
///
/// 为什么必须归一：`weights` 拿字节数当体积，`gzip_size` 拿字节流算 gzip，
/// 两者都受**检出时的行尾状态**影响。仓库里 `.gitattributes` 是
/// `* text=auto eol=lf`，blob 一律 LF；但 Windows 上工作树可能被别的工具写成
/// CRLF，此时 `git status` 仍是干净的（git 在算哈希前先归一化），体积却每行
/// 多 1 B。实测：`static/css/components.css` 工作树 32981 B／blob 31750 B，
/// 差别正好是 1231 个 CRLF；表里的 454.5 KB 因此虚高 1.2 KB，干净检出算回
/// 451.7 KB，E17 在 CI 上连红三次，本地却「通过」——两侧都不该依赖检出行尾。
///
/// 只对文本资产归一：字体等二进制文件原样返回，不能碰（gzip 前改字节会毁字体）。
///
/// # Errors
///
/// 读取文件失败时返回错误文本。
pub fn read_uniform(path: &Path) -> Result<Vec<u8>, String> {
    let data = fs::read(path).map_err(|e| format!("读取失败 {}: {e}", path.display()))?;
    if is_text_asset(path) && data.contains(&b'\r') {
        return Ok(data
            .split(|byte| *byte == b'\n')
            .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
            .collect::<Vec<&[u8]>>()
            .join(&b'\n'));
    }
    Ok(data)
}

/// 按扩展名判断是否文本资产（归一换行只对它们有意义）。
fn is_text_asset(path: &Path) -> bool {
    const TEXT: &[&str] = &[
        "css", "js", "toml", "json", "xml", "xsl", "html", "md", "txt", "svg", "map",
    ];
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| TEXT.contains(&ext.to_ascii_lowercase().as_str()))
}

/// 一段字节 gzip 后的大小（best 级别）。
///
/// # Errors
///
/// gzip 压缩过程失败时返回错误文本。
pub fn gzip_bytes(data: &[u8]) -> Result<u64, String> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::best());
    enc.write_all(data).map_err(|e| format!("gzip 失败: {e}"))?;
    let out = enc.finish().map_err(|e| format!("gzip 失败: {e}"))?;
    Ok(u64::try_from(out.len()).unwrap_or(u64::MAX))
}

/// 单文件 gzip 后的大小（best 级别）。
///
/// 公开给 `weights` 复用：开关体积表与站点指标用同一把尺子，否则两张表对不上。
/// 输入先过 [`read_uniform`]，所以同一份资产在 LF 与 CRLF 检出的机器上量出同值。
///
/// # Errors
///
/// 读取文件或 gzip 压缩失败时返回错误文本。
pub fn gzip_size(path: &Path) -> Result<u64, String> {
    gzip_bytes(&read_uniform(path)?)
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
    entries.sort_by_key(std::fs::DirEntry::file_name);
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
///
/// # Errors
///
/// 读取文件失败或条目值不是数值时返回错误文本。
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
/// 递归收集某扩展名文件（保留相对目录结构），供 `sass/css/sub/x.scss` 这类嵌套编译产物统计。
fn glob_recursive_sorted(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.filter_map(std::result::Result::ok) {
        let path = entry.path();
        if path.is_dir() {
            out.extend(glob_recursive_sorted(&path, ext));
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
    out.sort();
    out
}

fn glob_sorted(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<PathBuf> = entries
        .filter_map(std::result::Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == ext))
        .collect();
    out.sort();
    out
}

/// 站点内容级体积指标的一次计算结果。
pub struct SiteMetricsReport {
    /// 是否全部预算都未超出。
    pub ok: bool,
    /// 指标 JSON 文本。
    pub json: String,
    /// 供表格展示的（指标名, 渲染值）行。
    pub rows: Vec<(String, String)>,
    /// 超预算项的说明。
    pub failures: Vec<String>,
}

/// 计算站点内容级体积指标；`out` 为 `Some(path)` 时把 JSON 写到该文件
/// （父目录不存在则创建），`None` 时只返回报告、不落盘。
///
/// 拒绝把报告写进 `public/`：产物目录会原样部署，指标属于构建期数据。
///
/// # Errors
///
/// 产物目录缺失、读取预算或文件失败、输出路径落在 `public/` 内或写出失败时返回错误文本。
#[allow(
    clippy::too_many_lines,
    reason = "指标采集按产物目录一次遍历顺序展开，拆成多段反而反复传参与重算"
)]
pub fn run(
    public: &Path,
    theme: &Path,
    budgets: &Path,
    out: Option<&Path>,
) -> Result<SiteMetricsReport, String> {
    if !public.is_dir() {
        return Err(format!("缺少产物目录: {}", public.display()));
    }
    if let Some(path) = out {
        ensure_out_outside_public(public, path)?;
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
        .map(|p| fs::metadata(p).map_or(0, |m| m.len()))
        .sum();
    let html_total: u64 = html
        .iter()
        .map(|p| fs::metadata(p).map_or(0, |m| m.len()))
        .sum();
    let mut en_sizes = Vec::new();
    let mut other_sizes = Vec::new();
    for p in &html {
        let rel = p
            .strip_prefix(public)
            .map_err(|e| format!("路径不在产物目录内 {}: {e}", p.display()))?
            .to_string_lossy()
            .replace('\\', "/");
        let size = fs::metadata(p).map_or(0, |m| m.len());
        if rel.starts_with("en/") {
            en_sizes.push(size);
        } else {
            other_sizes.push(size);
        }
    }
    let max_html = html
        .iter()
        .map(|p| fs::metadata(p).map_or(0, |m| m.len()))
        .max()
        .unwrap_or(0);

    // CSS：优先统计产物里实际发布的 `public/css/`（由 `sass/css/*.scss` 构建期用 grass 编译压缩，
    // 与用户下载的字节一致）；没有产物 CSS 时回退主题 `static/css`（旧主题或最小测试骨架）。
    // 两者都缺失/为空必须报错，不能静默把 CSS 指标算成 0 让预算假通过。
    // JS/MathJax 仍从 `themes/<theme>/static` 统计（主题直接复制，无编译）。
    let theme_static = theme.join("static");
    let public_css = public.join("css");
    let theme_css = theme_static.join("css");
    let mut css_dir = public_css;
    let mut css_files = glob_recursive_sorted(&css_dir, "css");
    if css_files.is_empty() {
        css_dir = theme_css;
        css_files = glob_recursive_sorted(&css_dir, "css");
    }
    if css_files.is_empty() {
        return Err(format!(
            "找不到 CSS 产物：{} 与 {} 均不存在或为空（sass 编译产物不完整？）",
            public.join("css").display(),
            theme_static.join("css").display()
        ));
    }
    let js_dir = theme_static.join("js");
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
        let mut total = 0u64;
        for p in paths {
            total = total.saturating_add(gzip_size(p)?);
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
        (
            "html_count",
            Metric::Int(u64::try_from(html.len()).unwrap_or(u64::MAX)),
        ),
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
    if let Some(path) = out {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建输出目录失败 {}: {e}", parent.display()))?;
        }
        fs::write(path, json.as_bytes())
            .map_err(|e| format!("写入 {} 失败: {e}", path.display()))?;
    }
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

/// 拒绝把报告写进 `public/`（产物目录会原样部署，指标不得成为公开面）。
///
/// CLI 在调用 `run` 之前也直接用它校验 `--out`，这样"路径用错"能稳定映射到
/// 用法错误退出码，而不必靠匹配错误字符串。
///
/// 目标文件可能还不存在，因此先取"最近的存在祖先"做 canonicalize 再把剩余
/// 组件拼回去，避免符号链接或 Windows 短名绕过前缀比较；组件比较在小写化后
/// 进行，保证 Windows 大小写不敏感。
///
/// # Errors
///
/// `out` 解析后落在 `public` 内时返回错误文本。
pub fn ensure_out_outside_public(public: &Path, out: &Path) -> Result<(), String> {
    let public_real = canonicalize_nearest(&absolute(public));
    let out_real = canonicalize_nearest(&absolute(out));
    if path_parts(&out_real).starts_with(&path_parts(&public_real)) {
        return Err(format!(
            "拒绝把指标写进产物目录（产物即公开面）：{}",
            out.display()
        ));
    }
    Ok(())
}

/// 相对路径按当前目录展开成绝对路径。
fn absolute(path: &Path) -> PathBuf {
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map_or_else(|_| path.to_path_buf(), |cwd| cwd.join(path))
    }
}

/// canonicalize 最近的存在祖先，再把不存在的尾部组件拼回去。
fn canonicalize_nearest(path: &Path) -> PathBuf {
    let mut suffix: Vec<OsString> = Vec::new();
    let mut cursor = path.to_path_buf();
    loop {
        if let Ok(real) = fs::canonicalize(&cursor) {
            let mut out = real;
            for part in suffix.iter().rev() {
                out.push(part);
            }
            return out;
        }
        let Some(name) = cursor.file_name().map(OsString::from) else {
            return path.to_path_buf();
        };
        suffix.push(name);
        let Some(parent) = cursor.parent() else {
            return path.to_path_buf();
        };
        cursor = parent.to_path_buf();
    }
}

/// 路径的组件序列（Windows 上统一小写，按组件而非字符串比前缀）。
fn path_parts(path: &Path) -> Vec<String> {
    path.components()
        .map(|component| {
            let text = component.as_os_str().to_string_lossy().into_owned();
            if cfg!(windows) {
                text.to_lowercase()
            } else {
                text
            }
        })
        .collect()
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
        if i.saturating_add(1) != metrics.len() {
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
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 足够大的 CSS 负载：gzip 后仍大于 0.1 KB，避免 `kb()` 一位小数取整把断言压成 0.0。
    fn css_payload(tag: &str) -> String {
        let mut out = String::new();
        for i in 0..512u32 {
            let _ = writeln!(
                out,
                ".{tag}-{i}{{color:#{:06x};margin:{}px;padding:{}px}}",
                i.wrapping_mul(2_654_435_761) & 0x00ff_ffff,
                i.saturating_mul(3),
                i.saturating_mul(5)
            );
        }
        out
    }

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
                .map_or(0, |d| d.as_nanos())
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

    #[test]
    fn read_uniform_strips_cr_from_text_assets_only() {
        // 回归背景：2026-12-27 三次 CI 连红在 E17——`.gitattributes` 是
        // `* text=auto eol=lf`，blob 全是 LF，但 Windows 工作树被写成 CRLF 时
        // `git status` 仍干净（git 算哈希前先归一化），于是包子里的体积每行虚高 1 B。
        // 体积与 gzip 必须只看**归一化后**的内容，否则同一提交在两台机器上量出两个值。
        let dir = std::env::temp_dir().join(format!(
            "sepctl-uniform-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        fs::create_dir_all(&dir).expect("建临时目录");

        let text = dir.join("a.css");
        fs::write(&text, "a{}\r\nb{}\r\n").expect("写 CRLF css");
        let normalized = read_uniform(&text).expect("读 css");

        // 三件事一起断言：内容归一、归一后是纯 LF、字节数差正好等于 CR 个数。
        assert_eq!(normalized, b"a{}\nb{}\n", "文本资产必须把 CRLF 归一成 LF");
        assert!(!normalized.contains(&b'\r'), "归一后不该再有 CR");
        let raw = fs::read(&text).expect("读原始字节");
        assert_eq!(raw.len() - normalized.len(), 2, "两个 CRLF 各少 1 B");

        // 二进制资产原样返回：gzip 前改字体字节会毁文件。
        let binary = dir.join("a.woff2");
        fs::write(&binary, [0x00_u8, 0x0D, 0x0A, 0xFF]).expect("写伪字体");
        assert_eq!(
            read_uniform(&binary).expect("读二进制"),
            vec![0x00, 0x0D, 0x0A, 0xFF],
            "非文本资产不能碰字节"
        );

        // gzip 也走同一条路径：CRLF 与 LF 的同一内容必须压出同长。
        let lf = dir.join("b.css");
        fs::write(&lf, "a{}\nb{}\n").expect("写 LF css");
        assert_eq!(
            gzip_size(&text).expect("gzip CRLF"),
            gzip_size(&lf).expect("gzip LF"),
            "gzip 长度不该随检出时的行尾改变"
        );

        let _ = fs::remove_dir_all(&dir);
    }

    /// 造一个最小站点产物 + 主题 + 预算表。
    fn sample_site(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
        let base = std::env::temp_dir().join(format!(
            "sepctl-metrics-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let public = base.join("public");
        fs::create_dir_all(public.join("en")).expect("建产物目录");
        fs::write(public.join("index.html"), "<p>zh</p>").expect("写中文页");
        fs::write(public.join("en/index.html"), "<p>en</p>").expect("写英文页");
        let theme = base.join("themes").join("zola-sep");
        fs::create_dir_all(theme.join("static").join("css")).expect("建主题 static");
        fs::write(theme.join("theme.toml"), "name = \"zola-sep\"\n").expect("写 theme.toml");
        fs::write(
            theme.join("static").join("css").join("a.css"),
            css_payload("theme"),
        )
        .expect("写 css");
        let budgets = base.join("site-budgets.toml");
        fs::write(&budgets, "# c\n[budgets]\npublic_mb = 900.0\n").expect("写预算");
        (public, theme, budgets)
    }

    #[test]
    fn run_writes_metrics_outside_public() {
        let (public, theme, budgets) = sample_site("out");
        let out = public
            .parent()
            .expect("有父目录")
            .join("reports")
            .join("metrics.json");
        let report = run(&public, &theme, &budgets, Some(&out)).expect("算指标");
        assert!(report.ok, "{:?}", report.failures);
        // 报告自身字段保持不变（json/rows/failures），并落盘到 --out。
        assert!(report.json.contains("\"public_mb\""));
        assert!(out.is_file(), "{} 未写出", out.display());
        assert_eq!(
            fs::read_to_string(&out).expect("读回报告"),
            report.json,
            "--out 落盘内容应与 report.json 一致"
        );
        // 产物目录里不许出现 metrics.json（部署后它就是公开 URL）。
        assert!(
            !public.join("metrics.json").exists(),
            "public/metrics.json 不得再生成"
        );
        let _ = fs::remove_dir_all(public.parent().expect("有父目录"));
    }

    #[test]
    fn run_without_out_writes_nothing() {
        let (public, theme, budgets) = sample_site("noout");
        let report = run(&public, &theme, &budgets, None).expect("算指标");
        assert!(report.rows.iter().any(|(key, _)| key == "html_count"));
        assert!(!public.join("metrics.json").exists());
        let _ = fs::remove_dir_all(public.parent().expect("有父目录"));
    }

    #[test]
    fn out_inside_public_is_rejected() {
        let (public, theme, budgets) = sample_site("guard");
        let Err(err) = run(
            &public,
            &theme,
            &budgets,
            Some(&public.join("metrics.json")),
        ) else {
            panic!("产物目录内的输出必须被拒绝");
        };
        assert!(err.contains("拒绝"), "{err}");
        assert!(!public.join("metrics.json").exists());
        // 子目录同样拒绝（部署会连同子路径一起公开）。
        assert!(
            run(
                &public,
                &theme,
                &budgets,
                Some(&public.join("sub").join("metrics.json"))
            )
            .is_err()
        );
        let _ = fs::remove_dir_all(public.parent().expect("有父目录"));
    }

    fn metric(report: &SiteMetricsReport, key: &str) -> f64 {
        report
            .rows
            .iter()
            .find(|(name, _)| name == key)
            .and_then(|(_, value)| value.parse::<f64>().ok())
            .unwrap_or(-1.0)
    }

    #[test]
    fn public_css_is_preferred_and_nested_css_counted() {
        let (public, theme, budgets) = sample_site("pubcss");
        fs::create_dir_all(public.join("css/sub")).expect("建 public css");
        fs::write(public.join("css/fonts.css"), css_payload("fonts")).expect("写 fonts");
        fs::write(public.join("css/sub/nested.css"), css_payload("nested")).expect("写 nested");
        let report = run(&public, &theme, &budgets, None).expect("算指标");
        assert!(
            metric(&report, "css_gzip_kb") > 0.0,
            "public/css 应被统计：{:?}",
            report.rows
        );
        assert!(
            metric(&report, "fonts_css_gzip_kb") > 0.0,
            "public/css/fonts.css 应被统计"
        );
        let _ = fs::remove_dir_all(public.parent().expect("有父目录"));
    }

    #[test]
    fn empty_public_css_falls_back_to_theme_static() {
        let (public, theme, budgets) = sample_site("fallback");
        fs::create_dir_all(public.join("css")).expect("建空 public css");
        let report = run(&public, &theme, &budgets, None).expect("算指标");
        assert!(metric(&report, "css_gzip_kb") > 0.0);
        let _ = fs::remove_dir_all(public.parent().expect("有父目录"));
    }

    #[test]
    fn missing_css_everywhere_is_an_error() {
        let (public, theme, budgets) = sample_site("nocss");
        fs::remove_dir_all(theme.join("static/css")).expect("删主题 css");
        let Err(error) = run(&public, &theme, &budgets, None) else {
            panic!("找不到 CSS 必须报错，不能静默归零");
        };
        assert!(error.contains("找不到 CSS"), "{error}");
        let _ = fs::remove_dir_all(public.parent().expect("有父目录"));
    }
}
