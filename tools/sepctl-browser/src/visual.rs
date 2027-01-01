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
#[must_use]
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
                    .map(crate::i64_as_f64)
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
        .map_or(DEFAULT_TOLERANCE, |value| {
            u8::try_from(value.clamp(0, 255)).unwrap_or(DEFAULT_TOLERANCE)
        });
    let ratio = section
        .and_then(|visual| visual.get("diff_ratio_percent"))
        .and_then(toml::Value::as_float)
        .map_or(DEFAULT_DIFF_RATIO, |percent| percent / 100.0);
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

/// 读取大端 `u32`（越界返回 `None`）。
fn be_u32(bytes: &[u8], offset: usize) -> Option<u32> {
    let end = offset.checked_add(4)?;
    let slice = bytes.get(offset..end)?;
    let array: [u8; 4] = slice.try_into().ok()?;
    Some(u32::from_be_bytes(array))
}

/// 解析 IHDR 数据块并校验长度与非隔行约束。
fn parse_ihdr(body: &[u8]) -> Result<(u32, u32, u8, u8), String> {
    let ihdr = body.get(..13).ok_or_else(|| "IHDR 长度不足".to_string())?;
    let width = be_u32(ihdr, 0).ok_or_else(|| "IHDR 长度不足".to_string())?;
    let height = be_u32(ihdr, 4).ok_or_else(|| "IHDR 长度不足".to_string())?;
    let bit_depth = *ihdr.get(8).ok_or_else(|| "IHDR 长度不足".to_string())?;
    let color_type = *ihdr.get(9).ok_or_else(|| "IHDR 长度不足".to_string())?;
    if ihdr.get(12).copied() != Some(0) {
        return Err("不支持隔行 PNG".to_string());
    }
    Ok((width, height, bit_depth, color_type))
}

/// 把一行解码后的像素按通道数展开到 RGBA8 输出缓冲。
fn expand_pixel(
    current: &[u8],
    source: usize,
    channels: usize,
    pixels: &mut [u8],
    target: usize,
) -> Result<(), String> {
    match channels {
        4 => {
            let src = current
                .get(source..source.saturating_add(4))
                .ok_or_else(|| "PNG 像素数据不足".to_string())?;
            let dst = pixels
                .get_mut(target..target.saturating_add(4))
                .ok_or_else(|| "PNG 像素缓冲不足".to_string())?;
            dst.copy_from_slice(src);
        }
        3 => {
            let src = current
                .get(source..source.saturating_add(3))
                .ok_or_else(|| "PNG 像素数据不足".to_string())?;
            let dst = pixels
                .get_mut(target..target.saturating_add(3))
                .ok_or_else(|| "PNG 像素缓冲不足".to_string())?;
            dst.copy_from_slice(src);
            if let Some(alpha) = pixels.get_mut(target.saturating_add(3)) {
                *alpha = 255;
            }
        }
        _ => {
            let value = *current
                .get(source)
                .ok_or_else(|| "PNG 像素数据不足".to_string())?;
            for channel in 0..3 {
                if let Some(slot) = pixels.get_mut(target.saturating_add(channel)) {
                    *slot = value;
                }
            }
            if let Some(alpha) = pixels.get_mut(target.saturating_add(3)) {
                *alpha = 255;
            }
        }
    }
    Ok(())
}

/// PNG 解码（最小实现：8 位、非隔行；覆盖 Chrome `Page.captureScreenshot` 的输出）。
///
/// 为什么自己写：只为比对，不需要完整的 PNG 能力；引入 `png`/`image` 会让浏览器子系统
/// 多一个依赖面，而 Chrome 的输出格式是固定的（RGBA8、非隔行、filter 0–4）。
///
/// # Errors
///
/// 签名不符、数据块越界、IHDR 非法、位深/颜色类型不支持、解压失败或像素数据不足时
/// 返回错误说明。
pub fn decode_png(bytes: &[u8]) -> Result<Bitmap, String> {
    use flate2::read::ZlibDecoder;
    use std::io::Read;

    const SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    if !bytes.starts_with(&SIGNATURE) {
        return Err("不是 PNG（签名不符）".to_string());
    }
    let mut offset = 8usize;
    let mut width = 0u32;
    let mut height = 0u32;
    let mut color_type = 0u8;
    let mut bit_depth = 0u8;
    let mut idat = Vec::new();
    while bytes.len().saturating_sub(offset) >= 8 {
        let length_bytes: [u8; 4] = bytes
            .get(offset..offset.saturating_add(4))
            .and_then(|slice| slice.try_into().ok())
            .unwrap_or([0; 4]);
        let length = u32::from_be_bytes(length_bytes);
        let length = usize::try_from(length).unwrap_or(usize::MAX);
        let kind = bytes
            .get(offset.saturating_add(4)..offset.saturating_add(8))
            .unwrap_or_default();
        let start = offset.saturating_add(8);
        let end = start.saturating_add(length);
        let Some(body) = bytes.get(start..end) else {
            return Err("PNG 数据块越界".to_string());
        };
        match kind {
            b"IHDR" => {
                let (parsed_width, parsed_height, parsed_depth, parsed_color) = parse_ihdr(body)?;
                width = parsed_width;
                height = parsed_height;
                bit_depth = parsed_depth;
                color_type = parsed_color;
            }
            b"IDAT" => idat.extend_from_slice(body),
            b"IEND" => break,
            _ => {}
        }
        offset = end.saturating_add(4); // 跳过 CRC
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
    let width_px = usize::try_from(width).map_err(|_| "PNG 宽度超出平台范围".to_string())?;
    let height_px = usize::try_from(height).map_err(|_| "PNG 高度超出平台范围".to_string())?;
    let stride = width_px
        .checked_mul(channels)
        .ok_or_else(|| "PNG 行宽溢出".to_string())?;
    let row_bytes = stride
        .checked_add(1)
        .ok_or_else(|| "PNG 行宽溢出".to_string())?;
    let expected = row_bytes
        .checked_mul(height_px)
        .ok_or_else(|| "PNG 尺寸溢出".to_string())?;
    let mut raw = Vec::new();
    ZlibDecoder::new(idat.as_slice())
        .read_to_end(&mut raw)
        .map_err(|error| format!("PNG 解压失败：{error}"))?;
    if raw.len() < expected {
        return Err(format!(
            "PNG 像素数据不足（期望 {expected}，实际 {}）",
            raw.len()
        ));
    }
    let pixels = decode_pixels(&raw, width_px, height_px, channels, stride, row_bytes)?;
    Ok(Bitmap {
        width,
        height,
        pixels,
    })
}

/// 反滤波并展开全部扫描行到 RGBA8 缓冲。
fn decode_pixels(
    raw: &[u8],
    width_px: usize,
    height_px: usize,
    channels: usize,
    stride: usize,
    row_bytes: usize,
) -> Result<Vec<u8>, String> {
    let pixel_bytes = width_px
        .checked_mul(height_px)
        .and_then(|count| count.checked_mul(4))
        .ok_or_else(|| "PNG 尺寸溢出".to_string())?;
    let mut pixels = vec![0u8; pixel_bytes];
    let mut previous = vec![0u8; stride];
    let mut current = vec![0u8; stride];
    for row in 0..height_px {
        let base = row
            .checked_mul(row_bytes)
            .ok_or_else(|| "PNG 行偏移溢出".to_string())?;
        let filter = *raw
            .get(base)
            .ok_or_else(|| "PNG 像素数据不足".to_string())?;
        let line_start = base.saturating_add(1);
        let line_end = line_start.saturating_add(stride);
        let line = raw
            .get(line_start..line_end)
            .ok_or_else(|| "PNG 像素数据不足".to_string())?;
        current.copy_from_slice(line);
        unfilter_row(filter, &mut current, &previous, channels)?;
        let row_target_base = row
            .checked_mul(width_px)
            .and_then(|value| value.checked_mul(4))
            .ok_or_else(|| "PNG 行偏移溢出".to_string())?;
        for column in 0..width_px {
            let source = column
                .checked_mul(channels)
                .ok_or_else(|| "PNG 像素偏移溢出".to_string())?;
            let target = row_target_base
                .checked_add(
                    column
                        .checked_mul(4)
                        .ok_or_else(|| "PNG 像素偏移溢出".to_string())?,
                )
                .ok_or_else(|| "PNG 像素偏移溢出".to_string())?;
            expand_pixel(&current, source, channels, &mut pixels, target)?;
        }
        previous.copy_from_slice(&current);
    }
    Ok(pixels)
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
                let left = row.get(index.saturating_sub(bpp)).copied().unwrap_or(0);
                let Some(slot) = row.get_mut(index) else {
                    break;
                };
                *slot = slot.wrapping_add(left);
            }
        }
        2 => {
            for index in 0..row.len() {
                let up = previous.get(index).copied().unwrap_or(0);
                let Some(slot) = row.get_mut(index) else {
                    break;
                };
                *slot = slot.wrapping_add(up);
            }
        }
        3 => {
            for index in 0..row.len() {
                let left = if index >= bpp {
                    u16::from(row.get(index.saturating_sub(bpp)).copied().unwrap_or(0))
                } else {
                    0
                };
                let up = u16::from(previous.get(index).copied().unwrap_or(0));
                let average = u16::midpoint(left, up);
                let average = u8::try_from(average).unwrap_or(u8::MAX);
                let Some(slot) = row.get_mut(index) else {
                    break;
                };
                *slot = slot.wrapping_add(average);
            }
        }
        4 => {
            for index in 0..row.len() {
                let left = if index >= bpp {
                    row.get(index.saturating_sub(bpp)).copied().unwrap_or(0)
                } else {
                    0
                };
                let up = previous.get(index).copied().unwrap_or(0);
                let up_left = if index >= bpp {
                    previous
                        .get(index.saturating_sub(bpp))
                        .copied()
                        .unwrap_or(0)
                } else {
                    0
                };
                let predictor = paeth(left, up, up_left);
                let Some(slot) = row.get_mut(index) else {
                    break;
                };
                *slot = slot.wrapping_add(predictor);
            }
        }
        other => return Err(format!("未知 PNG 滤波器 {other}")),
    }
    Ok(())
}

/// Paeth 预测器。
fn paeth(left: u8, up: u8, up_left: u8) -> u8 {
    let p = i16::from(left)
        .checked_add(i16::from(up))
        .and_then(|sum| sum.checked_sub(i16::from(up_left)))
        .unwrap_or(0);
    let pa = p.checked_sub(i16::from(left)).unwrap_or(0).unsigned_abs();
    let pb = p.checked_sub(i16::from(up)).unwrap_or(0).unsigned_abs();
    let pc = p
        .checked_sub(i16::from(up_left))
        .unwrap_or(0)
        .unsigned_abs();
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
///
/// # Errors
///
/// 两图宽高不同，或位图尺寸/像素缓冲不一致时返回错误。
pub fn compare(base: &Bitmap, current: &Bitmap, tolerance: u8) -> Result<Diff, String> {
    if base.width != current.width || base.height != current.height {
        return Err(format!(
            "尺寸不同：基线 {}×{}，当前 {}×{}（视口或页面结构已变）",
            base.width, base.height, current.width, current.height
        ));
    }
    let width = usize::try_from(base.width).map_err(|_| "位图宽度超出平台范围".to_string())?;
    let height = usize::try_from(base.height).map_err(|_| "位图高度超出平台范围".to_string())?;
    let total = width
        .checked_mul(height)
        .ok_or_else(|| "位图尺寸溢出".to_string())?;
    let mut changed = 0usize;
    let mut max_delta = 0u8;
    for index in 0..total {
        let offset = index
            .checked_mul(4)
            .ok_or_else(|| "位图像素偏移溢出".to_string())?;
        let mut delta = 0u8;
        for channel in 0..4 {
            let at = offset.saturating_add(channel);
            let left = *base
                .pixels
                .get(at)
                .ok_or_else(|| "位图像素数据不足".to_string())?;
            let right = *current
                .pixels
                .get(at)
                .ok_or_else(|| "位图像素数据不足".to_string())?;
            delta = delta.max(left.abs_diff(right));
        }
        max_delta = max_delta.max(delta);
        if delta > tolerance {
            changed = changed.saturating_add(1);
        }
    }
    let ratio = if total == 0 {
        0.0
    } else {
        crate::usize_as_f64(changed) / crate::usize_as_f64(total)
    };
    Ok(Diff {
        changed,
        total,
        ratio,
        max_delta,
    })
}

/// 把当前截图写到文件（基线或产物）。
///
/// # Errors
///
/// 建目录失败、位图尺寸溢出或写文件失败时返回错误。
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
    push_chunk(&mut out, *b"IHDR", &ihdr);
    let width = usize::try_from(bitmap.width).map_err(|_| "位图宽度超出平台范围".to_string())?;
    let height = usize::try_from(bitmap.height).map_err(|_| "位图高度超出平台范围".to_string())?;
    let line_bytes = width
        .checked_mul(4)
        .ok_or_else(|| "位图行宽溢出".to_string())?;
    let max_raw = line_bytes
        .checked_mul(height)
        .and_then(|bytes| bytes.checked_add(height))
        .ok_or_else(|| "位图尺寸溢出".to_string())?;
    let mut raw = Vec::with_capacity(max_raw.max(bitmap.pixels.len().saturating_add(height)));
    for row in 0..height {
        raw.push(0);
        let start = row
            .checked_mul(line_bytes)
            .ok_or_else(|| "位图行偏移溢出".to_string())?;
        let end = start
            .checked_add(line_bytes)
            .ok_or_else(|| "位图行偏移溢出".to_string())?;
        let line = bitmap
            .pixels
            .get(start..end)
            .ok_or_else(|| "位图像素数据不足".to_string())?;
        raw.extend_from_slice(line);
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
    push_chunk(&mut out, *b"IDAT", &idat);
    push_chunk(&mut out, *b"IEND", &[]);
    std::fs::write(path, out).map_err(|error| format!("写 {} 失败：{error}", path.display()))
}

fn push_chunk(out: &mut Vec<u8>, kind: [u8; 4], body: &[u8]) {
    let length = u32::try_from(body.len()).unwrap_or(u32::MAX);
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(&kind);
    out.extend_from_slice(body);
    let mut crc_input = Vec::with_capacity(body.len().saturating_add(4));
    crc_input.extend_from_slice(&kind);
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
        assert_eq!(
            budgets.check(Some(1800.0), 0.05, 150.0),
            Vec::<String>::new()
        );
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
        push_chunk(&mut bytes, *b"IHDR", &ihdr);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        {
            use std::io::Write;
            encoder.write_all(&raw).expect("压缩");
        }
        let idat = encoder.finish().expect("finish");
        push_chunk(&mut bytes, *b"IDAT", &idat);
        push_chunk(&mut bytes, *b"IEND", &[]);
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
        push_chunk(&mut bytes, *b"IHDR", &ihdr);
        let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast());
        {
            use std::io::Write;
            encoder.write_all(&raw).expect("压缩");
        }
        let idat = encoder.finish().expect("finish");
        push_chunk(&mut bytes, *b"IDAT", &idat);
        push_chunk(&mut bytes, *b"IEND", &[]);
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
