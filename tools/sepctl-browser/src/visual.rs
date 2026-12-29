//! 视觉回归与性能预算（specs/086 T-18）：定时只报告，不阻断。
//!
//! 为什么不用 Lighthouse：Lighthouse 是 Node 工具，而本仓的「零 Node 边界」写死了
//! 站点与 CI 不引入 Node 工具链（唯一例外是 GitHub 官方 action 内部的运行时）。
//! 因此这里的口径是 **CDP 实测指标**（`perf::PerfSample` 的 LCP／CLS／TBT）＋
//! **截图像素比对**，两者都由 `sepctl-browser` 直接产出，不经过第三方工具。
//!
//! 三条约束：
//! 1. **截图必须固定视口、不截整页**：整页高度随内容漂移，比对的是"页面变没变"
//!    还是"内容长没长"就分不清了。
//! 2. **基线缺失时只记录，不判红**：首次运行（或换了 runner 字体）得到的是新基线，
//!    把它判成"回归"只会训练人忽略红色。`--update-baseline` 才写基线。
//! 3. **比对要容忍编码噪声**：同一页面的 PNG 在不同 Chrome 版本上会有细微抗锯齿差异，
//!    逐通道差值 ≤ tolerance 的像素不计入变化。

use crate::matrix::{Theme, Viewport};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// 一个视觉回归用例。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisualCase {
    /// 路由（站内绝对路径，如 `/`、`/demo/entry/`）。
    pub route: String,
    /// 主题（浅色／深色）。
    pub theme: Theme,
    /// 视口（固定 1280×800：桌面三栏的稳定形态）。
    pub viewport: Viewport,
}

/// 视觉回归默认视口。宽 1280 覆盖三栏（≥80rem 才有右栏），高 800 足够露出首屏结构。
pub const VISUAL_VIEWPORT: Viewport = Viewport {
    width: 1280,
    height: 800,
};

/// 比对容差：逐通道差值 ≤ 该值视为"未变化"（抗锯齿／色彩管理噪声）。
pub const DEFAULT_TOLERANCE: u8 = 12;

/// 变化像素占比超过该值即判为"有差异"（0.2% 起步：单个工具提示的位移不至于误报）。
pub const DEFAULT_DIFF_RATIO: f64 = 0.002;

/// 性能预算（单位写在键名里）。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Budgets {
    /// LCP 上限（毫秒）。`None` = 不判定。
    pub lcp_ms: Option<f64>,
    /// CLS 上限。
    pub cls: Option<f64>,
    /// TBT 上限（毫秒）。
    pub tbt_ms: Option<f64>,
}

impl Budgets {
    /// 逐项比较，返回违规描述（空 = 全部在预算内）。
    ///
    /// LCP 为 `None`（观测不到，例如纯色页没有内容绘制）时**不判违规**：
    /// 那是"测不到"，不是"太慢"。
    #[must_use]
    pub fn check(&self, lcp_ms: Option<f64>, cls: f64, tbt_ms: f64) -> Vec<String> {
        let mut out = Vec::new();
        if let (Some(limit), Some(actual)) = (self.lcp_ms, lcp_ms)
            && actual > limit
        {
            out.push(format!("LCP {actual:.0} ms > 预算 {limit:.0} ms"));
        }
        if let Some(limit) = self.cls
            && cls > limit
        {
            out.push(format!("CLS {cls:.4} > 预算 {limit:.4}"));
        }
        if let Some(limit) = self.tbt_ms
            && tbt_ms > limit
        {
            out.push(format!("TBT {tbt_ms:.0} ms > 预算 {limit:.0} ms"));
        }
        out
    }

    /// 序列化（报告用）。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "lcp_ms": self.lcp_ms, "cls": self.cls, "tbt_ms": self.tbt_ms })
    }
}

/// 从 TOML 解析预算段的 `[budgets]` 表；缺项按"不判定"。
pub fn parse_budgets(table: &toml::Value) -> Budgets {
    let get = |key: &str| {
        table
            .get("budgets")
            .and_then(|budgets| budgets.get(key))
            .and_then(toml::Value::as_float)
            .or_else(|| {
                table
                    .get("budgets")
                    .and_then(|budgets| budgets.get(key))
                    .and_then(toml::Value::as_integer)
                    .map(|value| value as f64)
            })
    };
    Budgets {
        lcp_ms: get("lcp_ms"),
        cls: get("cls"),
        tbt_ms: get("tbt_ms"),
    }
}

/// 从 TOML 解析页面清单（`[[page]] route = "/x/"`）；为空时用内置代表页。
pub fn parse_routes(table: &toml::Value) -> Vec<String> {
    let mut routes = Vec::new();
    if let Some(pages) = table.get("page").and_then(toml::Value::as_array) {
        for page in pages {
            if let Some(route) = page.get("route").and_then(toml::Value::as_str)
                && !route.trim().is_empty()
            {
                routes.push(route.trim().to_string());
            }
        }
    }
    if routes.is_empty() {
        // 三页代表：首页（入口形态）、组件演示页（提示块/徽标/图片）、手写目录章页（长文+右栏大纲）。
        routes = vec![
            "/".to_string(),
            "/demo/components/".to_string(),
            "/manual/chapter-one/".to_string(),
        ];
    }
    routes
}

/// 从 TOML 解析 `[visual]` 段：逐通道容差与变化占比阈值（百分比 → 比例）。
///
/// 返回 `(tolerance, diff_ratio)`；缺项用内置默认。
#[must_use]
pub fn parse_visual_settings(table: &toml::Value) -> (u8, f64) {
    let section = table.get("visual");
    let tolerance = section
        .and_then(|visual| visual.get("tolerance"))
        .and_then(toml::Value::as_integer)
        .map(|value| u8::try_from(value.clamp(0, 255)).unwrap_or(DEFAULT_TOLERANCE))
        .unwrap_or(DEFAULT_TOLERANCE);
    let ratio = section
        .and_then(|visual| visual.get("diff_ratio_percent"))
        .and_then(toml::Value::as_float)
        .map(|percent| percent / 100.0)
        .unwrap_or(DEFAULT_DIFF_RATIO);
    (tolerance, ratio)
}

/// 路由 + 主题 → 基线文件名（`/demo/entry/` + dark → `demo-entry-dark.png`）。
#[must_use]
pub fn baseline_name(route: &str, theme: Theme) -> String {
    let trimmed = route.trim_matches('/');
    let slug = if trimmed.is_empty() {
        "home".to_string()
    } else {
        trimmed.replace('/', "-")
    };
    format!("{slug}-{}.png", theme.as_str())
}

/// 构造用例矩阵：每个路由 × 浅色／深色。
#[must_use]
pub fn cases(routes: &[String], themes: &[Theme]) -> Vec<VisualCase> {
    let mut out = Vec::new();
    for route in routes {
        for theme in themes {
            out.push(VisualCase {
                route: route.clone(),
                theme: *theme,
                viewport: VISUAL_VIEWPORT,
            });
        }
    }
    out
}

/// 解码后的 RGBA8 位图。
#[derive(Debug, Clone)]
pub struct Bitmap {
    /// 宽（像素）。
    pub width: u32,
    /// 高（像素）。
    pub height: u32,
    /// 行优先 RGBA，长度 = width × height × 4。
    pub pixels: Vec<u8>,
}

impl Bitmap {
    /// 是否为空白位图（全透明/全同色），用来识别"截图没截到东西"。
    ///
    /// 必须按**像素**（4 字节）比较：按字节比会把 `[7,200,30,255]` 这种纯色图判成
    /// "有内容"（三个通道字节都不等于首字节 7），从而让白屏检测永远失效。
    #[must_use]
    pub fn is_blank(&self) -> bool {
        let (pixels, remainder) = self.pixels.as_chunks::<4>();
        let Some(head) = pixels.first() else {
            return true;
        };
        remainder.is_empty() && pixels.iter().all(|pixel| pixel == head)
    }
}

/// PNG 解码（最小实现：8 位、非隔行；覆盖 Chrome `Page.captureScreenshot` 的输出）。
///
/// 为什么自己写：只为比对，不需要完整的 PNG 能力；引入 `png`/`image` 会让浏览器子系统
/// 多一个依赖面，而 Chrome 的输出格式是固定的（RGBA8、非隔行、filter 0–4）。
pub fn decode_png(bytes: &[u8]) -> Result<Bitmap, String> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    if bytes.len() < 8 || bytes[..8] != [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a] {
        return Err("不是 PNG（签名不符）".to_string());
    }
    let mut offset = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut color_type = 0u8;
    let mut bit_depth = 0u8;
    let mut idat = Vec::new();
    while offset + 8 <= bytes.len() {
        let length = u32::from_be_bytes([
            bytes[offset],
            bytes[offset + 1],
            bytes[offset + 2],
            bytes[offset + 3],
        ]) as usize;
        let kind = &bytes[offset + 4..offset + 8];
        let start = offset + 8;
        let end = start.saturating_add(length);
        if end > bytes.len() {
            return Err("PNG 数据块越界".to_string());
        }
        let body = &bytes[start..end];
        match kind {
            b"IHDR" => {
                if body.len() < 13 {
                    return Err("IHDR 长度不足".to_string());
                }
                width = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
                height = u32::from_be_bytes([body[4], body[5], body[6], body[7]]);
                bit_depth = body[8];
                color_type = body[9];
                if body[12] != 0 {
                    return Err("不支持隔行 PNG".to_string());
                }
            }
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        offset = end + 4; // 跳过 CRC
    }
    if width == 0 || height == 0 {
        return Err("PNG 缺少 IHDR".to_string());
    }
    if bit_depth != 8 {
        return Err(format!("只支持 8 位 PNG，收到 {bit_depth} 位"));
    }
    let channels = match color_type {
        6 => 4usize, // RGBA
        2 => 3,      // RGB
        0 => 1,      // 灰度
        other => return Err(format!("不支持的 PNG 颜色类型 {other}")),
    };
    let stride = width as usize * channels;
    let mut raw = Vec::new();
    ZlibDecoder::new(&idat[..])
        .read_to_end(&mut raw)
        .map_err(|error| format!("PNG 解压失败：{error}"))?;
    if raw.len() < (stride + 1) * height as usize {
        return Err(format!(
            "PNG 像素数据不足（期望 {}，实际 {}）",
            (stride + 1) * height as usize,
            raw.len()
        ));
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    let mut previous = vec![0u8; stride];
    let mut current = vec![0u8; stride];
    for row in 0..height as usize {
        let base = row * (stride + 1);
        let filter = raw[base];
        current.copy_from_slice(&raw[base + 1..base + 1 + stride]);
        unfilter_row(filter, &mut current, &previous, channels)?;
        for column in 0..width as usize {
            let source = column * channels;
            let target = (row * width as usize + column) * 4;
            match channels {
                4 => pixels[target..target + 4].copy_from_slice(&current[source..source + 4]),
                3 => {
                    pixels[target..target + 3].copy_from_slice(&current[source..source + 3]);
                    pixels[target + 3] = 255;
                }
                _ => {
                    let value = current[source];
                    pixels[target] = value;
                    pixels[target + 1] = value;
                    pixels[target + 2] = value;
                    pixels[target + 3] = 255;
                }
            }
        }
        previous.copy_from_slice(&current);
    }
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}

/// 反滤波（PNG 规范 9.2：None/Sub/Up/Average/Paeth）。
///
/// `bpp` 必须是**每像素字节数**（RGB=3、RGBA=4）：Sub／Average／Paeth 都用它做"左邻"。
/// 写死 4 会把 RGB 截图整行错位（实测症状：截图变成水平条纹、两次不同页面竟逐字节相同）。
fn unfilter_row(filter: u8, row: &mut [u8], previous: &[u8], bpp: usize) -> Result<(), String> {
    match filter {
        0 => {}
        1 => {
            for index in bpp..row.len() {
                row[index] = row[index].wrapping_add(row[index - bpp]);
            }
        }
        2 => {
            for index in 0..row.len() {
                row[index] = row[index].wrapping_add(previous[index]);
            }
        }
        3 => {
            for index in 0..row.len() {
                let left = if index >= bpp {
                    u16::from(row[index - bpp])
                } else {
                    0
                };
                let up = u16::from(previous[index]);
                row[index] = row[index].wrapping_add(((left + up) / 2) as u8);
            }
        }
        4 => {
            for index in 0..row.len() {
                let left = if index >= bpp { row[index - bpp] } else { 0 };
                let up = previous[index];
                let up_left = if index >= bpp {
                    previous[index - bpp]
                } else {
                    0
                };
                row[index] = row[index].wrapping_add(paeth(left, up, up_left));
            }
        }
        other => return Err(format!("未知 PNG 滤波器 {other}")),
    }
    Ok(())
}

/// Paeth 预测器。
fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let p = i16::from(left) + i16::from(up) - i16::from(up_left);
    let pa = (p - i16::from(left)).abs();
    let pb = (p - i16::from(up)).abs();
    let pc = (p - i16::from(up_left)).abs();
    if pa <= pb && pa <= pc {
        left
    } else if pb <= pc {
        up
    } else {
        up_left
    }
}

/// 两图比对结果。
#[derive(Debug, Clone, PartialEq)]
pub struct Diff {
    /// 变化像素数（逐通道最大差值 > tolerance）。
    pub changed: usize,
    /// 总像素数。
    pub total: usize,
    /// 变化占比。
    pub ratio: f64,
    /// 最大单通道差值。
    pub max_delta: u8,
}

/// 比对两张位图；尺寸不同直接判"不可比"（说明视口或产物变了）。
pub fn compare(base: &Bitmap, current: &Bitmap, tolerance: u8) -> Result<Diff, String> {
    if base.width != current.width || base.height != current.height {
        return Err(format!(
            "尺寸不同：基线 {}×{}，当前 {}×{}（视口或页面结构已变）",
            base.width, base.height, current.width, current.height
        ));
    }
    let total = base.width as usize * base.height as usize;
    let mut changed = 0usize;
    let mut max_delta = 0u8;
    for index in 0..total {
        let offset = index * 4;
        let mut delta = 0u8;
        for channel in 0..4 {
            let left = base.pixels[offset + channel];
            let right = current.pixels[offset + channel];
            delta = delta.max(left.abs_diff(right));
        }
        max_delta = max_delta.max(delta);
        if delta > tolerance {
            changed += 1;
        }
    }
    Ok(Diff {
        changed,
        total,
        ratio: changed as f64 / total as f64,
        max_delta,
    })
}

/// 把当前截图写到文件（基线或产物）。
pub fn write_bitmap_png(bitmap: &Bitmap, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|error| format!("建目录失败：{error}"))?;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    let ihdr = {
        let mut body = Vec::with_capacity(13);
        body.extend_from_slice(&bitmap.width.to_be_bytes());
        body.extend_from_slice(&bitmap.height.to_be_bytes());
        body.extend_from_slice(&[8, 6, 0, 0, 0]);
        body
    };
    push_chunk(&mut out, b"IHDR", &ihdr);
    let mut raw = Vec::with_capacity(bitmap.pixels.len() + bitmap.height as usize);
    for row in 0..bitmap.height as usize {
        raw.push(0);
        let start = row * bitmap.width as usize * 4;
        raw.extend_from_slice(&bitmap.pixels[start..start + bitmap.width as usize * 4]);
    }
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
    {
        use std::io::Write;
        encoder
            .write_all(&raw)
            .map_err(|error| format!("PNG 压缩失败：{error}"))?;
    }
    let idat = encoder
        .finish()
        .map_err(|error| format!("PNG 压缩失败：{error}"))?;
    push_chunk(&mut out, b"IDAT", &idat);
    push_chunk(&mut out, b"IEND", &[]);
    std::fs::write(path, out).map_err(|error| format!("写 {} 失败：{error}", path.display()))
}

fn push_chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(&(body.len() as u32).to_be_bytes());
    out.extend_from_slice(kind);
    out.extend_from_slice(body);
    let mut crc_input = Vec::with_capacity(4 + body.len());
    crc_input.extend_from_slice(kind);
    crc_input.extend_from_slice(body);
    out.extend_from_slice(&crc32(&crc_input).to_be_bytes());
}

/// CRC-32（PNG 分块校验；IEEE 802.3 多项式）。
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// 单个用例的结果。
#[derive(Debug, Clone)]
pub struct CaseResult {
    /// 路由。
    pub route: String,
    /// 主题。
    pub theme: String,
    /// 截图路径（产物目录下）。
    pub screenshot: PathBuf,
    /// 性能样本（`None` = 未采样）。
    pub lcp_ms: Option<f64>,
    /// CLS。
    pub cls: f64,
    /// TBT（毫秒）。
    pub tbt_ms: f64,
    /// 与基线的比对（`None` = 无基线或不可比，`detail` 说明原因）。
    pub diff: Option<Diff>,
    /// 比对结论：`baseline`（首跑写基线）／`same`／`changed`／`error`。
    pub status: &'static str,
    /// 状态说明。
    pub detail: String,
}

impl CaseResult {
    /// 序列化。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "route": self.route,
            "theme": self.theme,
            "screenshot": self.screenshot.display().to_string(),
            "lcp_ms": self.lcp_ms,
            "cls": self.cls,
            "tbt_ms": self.tbt_ms,
            "status": self.status,
            "detail": self.detail,
            "diff": self.diff.as_ref().map(|diff| json!({
                "changed": diff.changed,
                "total": diff.total,
                "ratio": diff.ratio,
                "max_delta": diff.max_delta,
            })),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Bitmap {
        let mut pixels = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            pixels.extend_from_slice(&rgba);
        }
        Bitmap {
            width,
            height,
            pixels,
        }
    }

    #[test]
    fn budgets_flag_only_exceeded_items() {
        let budgets = Budgets {
            lcp_ms: Some(2000.0),
            cls: Some(0.1),
            tbt_ms: Some(200.0),
        };
        assert!(budgets.check(Some(1800.0), 0.05, 150.0).is_empty());
        let violations = budgets.check(Some(2600.0), 0.2, 350.0);
        assert_eq!(violations.len(), 3, "{violations:?}");
        // LCP 观测不到不算超预算（"测不到"≠"太慢"）。
        assert_eq!(budgets.check(None, 0.05, 150.0).len(), 0);
    }

    #[test]
    fn parse_budgets_reads_integers_and_floats() {
        let text = "[budgets]\nlcp_ms = 2500\ncls = 0.1\ntbt_ms = 300\n";
        let parsed: toml::Value = toml::from_str(text).expect("toml");
        let budgets = parse_budgets(&parsed);
        assert_eq!(budgets.lcp_ms, Some(2500.0));
        assert_eq!(budgets.cls, Some(0.1));
        assert_eq!(budgets.tbt_ms, Some(300.0));
    }

    #[test]
    fn parse_routes_falls_back_to_representative_pages() {
        let empty: toml::Value = toml::from_str("[budgets]\ncls = 0.1\n").expect("toml");
        let routes = parse_routes(&empty);
        assert_eq!(routes.len(), 3);
        assert_eq!(routes[0], "/");
        let with_pages: toml::Value =
            toml::from_str("[[page]]\nroute = \"/a/\"\n[[page]]\nroute = \"/b/\"\n").expect("toml");
        assert_eq!(parse_routes(&with_pages), vec!["/a/", "/b/"]);
    }

    #[test]
    fn baseline_names_are_stable_and_filesystem_safe() {
        assert_eq!(baseline_name("/", Theme::Light), "home-light.png");
        assert_eq!(
            baseline_name("/demo/entry/", Theme::Dark),
            "demo-entry-dark.png"
        );
        assert_eq!(
            baseline_name("/manual/chapter-one/", Theme::Light),
            "manual-chapter-one-light.png"
        );
    }

    #[test]
    fn compare_counts_pixels_beyond_tolerance() {
        let base = solid(4, 2, [10, 10, 10, 255]);
        let mut current = base.clone();
        // 一个像素差 40（> 12）→ 记 1；一个像素差 5（≤ 12）→ 不记。
        current.pixels[0] = 50;
        current.pixels[4] = 15;
        let diff = compare(&base, &current, DEFAULT_TOLERANCE).expect("同尺寸可比");
        assert_eq!(diff.changed, 1);
        assert_eq!(diff.total, 8);
        assert_eq!(diff.max_delta, 40);
        assert!((diff.ratio - 0.125).abs() < f64::EPSILON);
    }

    #[test]
    fn compare_rejects_size_mismatch() {
        let base = solid(4, 2, [0, 0, 0, 255]);
        let current = solid(4, 3, [0, 0, 0, 255]);
        let error = compare(&base, &current, DEFAULT_TOLERANCE).expect_err("尺寸不同必须报错");
        assert!(error.contains("尺寸不同"), "{error}");
    }

    #[test]
    fn png_roundtrip_preserves_pixels() {
        let bitmap = solid(3, 2, [7, 200, 30, 255]);
        let dir = std::env::temp_dir().join(format!("sepctl-visual-{}", std::process::id()));
        let path = dir.join("roundtrip.png");
        write_bitmap_png(&bitmap, &path).expect("写 PNG");
        let bytes = std::fs::read(&path).expect("读 PNG");
        let decoded = decode_png(&bytes).expect("解码 PNG");
        assert_eq!(decoded.width, 3);
        assert_eq!(decoded.height, 2);
        assert_eq!(decoded.pixels, bitmap.pixels);
        // 纯色图在视觉回归里等于"没截到内容"：is_blank 必须报 true（由调用方判缺失）。
        assert!(decoded.is_blank());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn decode_rejects_non_png() {
        assert!(decode_png(b"not a png").is_err());
    }

    #[test]
    fn rle_rows_from_chrome_style_filter_type_2_roundtrip() {
        // 手工构造一张 2×2 RGB PNG（filter=Up，第二行等于第一行），验证反滤波与通道展开。
        // RGB（color type 2）是 Chrome 截图的常见输出；反滤波的左邻步长必须是 3 而不是 4。
        let mut raw = Vec::new();
        raw.extend_from_slice(&[2, 10, 20, 30, 10, 20, 30]); // 第一行：Up 参考全 0，原值
        raw.extend_from_slice(&[2, 0, 0, 0, 0, 0, 0]); // 第二行：Up 后与第一行相同
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let ihdr = {
            let mut body = Vec::new();
            body.extend_from_slice(&2u32.to_be_bytes());
            body.extend_from_slice(&2u32.to_be_bytes());
            body.extend_from_slice(&[8, 2, 0, 0, 0]);
            body
        };
        push_chunk(&mut bytes, b"IHDR", &ihdr);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        {
            use std::io::Write;
            encoder.write_all(&raw).expect("压缩");
        }
        let idat = encoder.finish().expect("finish");
        push_chunk(&mut bytes, b"IDAT", &idat);
        push_chunk(&mut bytes, b"IEND", &[]);
        let decoded = decode_png(&bytes).expect("解码");
        assert_eq!(decoded.width, 2);
        assert_eq!(decoded.height, 2);
        assert_eq!(&decoded.pixels[0..4], &[10, 20, 30, 255]);
        // 2×2 位图共 16 字节：第 2 行第 1 个像素在 [12..16]。
        assert_eq!(&decoded.pixels[12..16], &[10, 20, 30, 255]);
    }

    #[test]
    fn sub_filter_uses_rgb_stride() {
        // filter=Sub + RGB：每像素左邻前进 3 字节。写死 4 会让 P2 变成 5+P1 而不是 5+P1，
        // 这里用「逐像素递增 1」的可辨识序列钉住步长。
        let mut raw = Vec::new();
        raw.extend_from_slice(&[1, 10, 20, 30, 1, 2, 3]); // P1=10,20,30；P2 = P1 + (1,2,3)
        let mut bytes = vec![0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
        let ihdr = {
            let mut body = Vec::new();
            body.extend_from_slice(&2u32.to_be_bytes());
            body.extend_from_slice(&1u32.to_be_bytes());
            body.extend_from_slice(&[8, 2, 0, 0, 0]);
            body
        };
        push_chunk(&mut bytes, b"IHDR", &ihdr);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        {
            use std::io::Write;
            encoder.write_all(&raw).expect("压缩");
        }
        let idat = encoder.finish().expect("finish");
        push_chunk(&mut bytes, b"IDAT", &idat);
        push_chunk(&mut bytes, b"IEND", &[]);
        let decoded = decode_png(&bytes).expect("解码");
        assert_eq!(&decoded.pixels[0..4], &[10, 20, 30, 255]);
        assert_eq!(&decoded.pixels[4..8], &[11, 22, 33, 255]);
    }

    #[test]
    fn cases_multiply_routes_by_themes() {
        let routes = vec!["/".to_string(), "/a/".to_string()];
        let made = cases(&routes, &[Theme::Light, Theme::Dark]);
        assert_eq!(made.len(), 4);
        assert_eq!(made[0].route, "/");
        assert_eq!(made[0].theme, Theme::Light);
        assert_eq!(made[1].theme, Theme::Dark);
        assert_eq!(made[2].route, "/a/");
    }
}
