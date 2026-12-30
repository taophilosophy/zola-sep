//! 交互态对比度断言（顶栏语言切换按钮）。
//!
//! 由来（2026-12-30 实测缺陷）：贴顶态（页首透明顶栏叠在 hero 上）下，鼠标悬停语言按钮
//! 「简体中文」时整块变白、四个字不可见——`.sep-lang-trigger:hover` 给的是不透明浅纸底
//! `--sep-bg-soft`，而贴顶规则把文字染成 `#ffffff`（特异性更高），浅色主题合成"浅底白字"。
//!
//! 这里的断言走**真实交互**而不是静态读 CSS 文本：`Input.dispatchMouseEvent` 把鼠标移到
//! 触发按钮中心（由 `move_mouse` 发出），等两帧后读 `getComputedStyle` 的 `color` 与
//! `backgroundColor`，按 WCAG 2.x 对比度判定：
//! * 背景**不透明**（alpha ≥ 0.999）：文字与背景对比度必须 ≥ 4.5:1；
//! * 背景**半透明**（alpha < 0.999，贴顶态药丸/透明顶栏的写法）：文字必须是浅色
//!   （相对亮度 ≥ 0.6），因为其背后是深色 hero 图；
//! * 触发按钮不存在 / 文本被窄屏隐藏（`<60rem` 只留图标）时跳过，不产生假红。
//!
//! 对比度数学是纯函数，见下方单测；CDP 交互部分由 `lib.rs` 的 `hover_contrast` 编排。

use serde_json::{Value, json};

/// 半透明背景下"文字必须足够浅"的相对亮度门槛。
pub const LIGHT_TEXT_LUMINANCE: f64 = 0.6;
/// 不透明背景下 WCAG AA 正文最低对比度。
pub const MIN_CONTRAST: f64 = 4.5;

/// 一条交互态对比度失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContrastFailure {
    /// 判定码（`contrast/hover` 等）。
    pub rule: &'static str,
    /// 细节，直接进报告。
    pub detail: String,
}

impl ContrastFailure {
    /// 序列化为报告里的形状。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "rule": self.rule, "detail": self.detail })
    }
}

/// 解析 `getComputedStyle` 返回的颜色：`rgb(r, g, b)`、`rgba(r, g, b, a)`，以及
/// CSS Color 4 的空格/斜杠写法（`rgb(r g b / 50%)`）。
#[must_use]
pub fn parse_css_color(text: &str) -> Option<(u8, u8, u8, f64)> {
    let trimmed = text.trim();
    let inner = trimmed
        .strip_prefix("rgba")
        .or_else(|| trimmed.strip_prefix("rgb"))?
        .trim_start();
    let inner = inner.strip_prefix('(')?.strip_suffix(')')?;
    let parts: Vec<&str> = inner
        .split(|ch: char| ch == ',' || ch == '/' || ch.is_whitespace())
        .filter(|part| !part.is_empty())
        .collect();
    if parts.len() != 3 && parts.len() != 4 {
        return None;
    }
    let channel = |part: &str| {
        part.parse::<f64>()
            .ok()
            .map(|value| value.round().clamp(0.0, 255.0) as u8)
    };
    let r = channel(parts[0])?;
    let g = channel(parts[1])?;
    let b = channel(parts[2])?;
    let alpha = if parts.len() == 4 {
        let raw = parts[3];
        if let Some(percent) = raw.strip_suffix('%') {
            (percent.parse::<f64>().ok()? / 100.0).clamp(0.0, 1.0)
        } else {
            raw.parse::<f64>().ok()?.clamp(0.0, 1.0)
        }
    } else {
        1.0
    };
    Some((r, g, b, alpha))
}

/// WCAG 2.x 相对亮度（sRGB 线性化后加权）。
#[must_use]
pub fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    fn linear(channel: u8) -> f64 {
        let value = f64::from(channel) / 255.0;
        if value <= 0.040_45 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
}

/// 两个相对亮度之间的 WCAG 对比度（1.0–21.0）。
#[must_use]
pub fn contrast_ratio(first: f64, second: f64) -> f64 {
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

/// 判定一份悬停态采样是否违规。
///
/// 采样字段（由 [`MEASURE_SCRIPT`] 产出）：`skip`、`hovered`、`color`、`background`、
/// `at_top`。`skip` 非空表示该页/该视口不适用（无按钮、窄屏隐藏文案等），返回 `None`。
#[must_use]
pub fn judge(sample: &Value) -> Option<ContrastFailure> {
    if sample["skip"]
        .as_str()
        .is_some_and(|reason| !reason.is_empty())
    {
        return None;
    }
    if sample["hovered"].as_bool() != Some(true) {
        return Some(ContrastFailure {
            rule: "contrast/hover-not-applied",
            detail: "鼠标移动到语言按钮后未进入 :hover（交互探针未生效，无法判定）".to_string(),
        });
    }
    let color_text = sample["color"].as_str().unwrap_or_default();
    let background_text = sample["background"].as_str().unwrap_or_default();
    let at_top = sample["at_top"].as_bool().unwrap_or(false);
    let (Some((cr, cg, cb, _)), Some((br, bg, bb, alpha))) = (
        parse_css_color(color_text),
        parse_css_color(background_text),
    ) else {
        return Some(ContrastFailure {
            rule: "contrast/unparsed-color",
            detail: format!(
                "无法解析悬停态颜色：color={color_text:?} background={background_text:?}"
            ),
        });
    };
    let text_luminance = relative_luminance(cr, cg, cb);
    if alpha < 0.999 {
        // 半透明底：背后是 hero 图，无法静态合成；只要求文字足够浅（与设计一致）。
        if text_luminance < LIGHT_TEXT_LUMINANCE {
            return Some(ContrastFailure {
                rule: "contrast/translucent-bg",
                detail: format!(
                    "悬停/展开时背景为半透明（{background_text}），但文字不是浅色（{color_text}，相对亮度 {text_luminance:.2}）"
                ),
            });
        }
        return None;
    }
    let background_luminance = relative_luminance(br, bg, bb);
    let ratio = contrast_ratio(text_luminance, background_luminance);
    if ratio < MIN_CONTRAST {
        return Some(ContrastFailure {
            rule: "contrast/hover",
            detail: format!(
                "悬停/展开时文字与背景对比度 {ratio:.2}:1 < {MIN_CONTRAST}:1（文字 {color_text}，背景 {background_text}，贴顶={at_top}）"
            ),
        });
    }
    None
}

/// 步骤一：定位语言触发按钮中心（找不到/不适用时返回 `skip`）。
pub const TARGET_SCRIPT: &str = r#"(() => {
  const el = document.querySelector('.sep-lang-trigger');
  if (!el) return { skip: 'no-trigger' };
  const cs = getComputedStyle(el);
  if (cs.display === 'none' || cs.visibility === 'hidden') return { skip: 'hidden' };
  const label = el.querySelector('.sep-lang-current');
  const labelShown = label
    ? getComputedStyle(label).display !== 'none' && label.textContent.trim() !== ''
    : el.textContent.trim() !== '';
  if (!labelShown) return { skip: 'no-label' };
  const rect = el.getBoundingClientRect();
  if (rect.width <= 0 || rect.height <= 0) return { skip: 'no-box' };
  if (rect.bottom < 0 || rect.top > window.innerHeight) return { skip: 'offscreen' };
  return { skip: '', x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 };
})()"#;

/// 步骤二：鼠标移动后等两帧，让 `:hover` 样式落定。
pub const SETTLE_SCRIPT: &str = "new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve(true))))";

/// 步骤三：读悬停态计算样式。
pub const MEASURE_SCRIPT: &str = r#"(() => {
  const el = document.querySelector('.sep-lang-trigger');
  if (!el) return { skip: 'no-trigger' };
  const cs = getComputedStyle(el);
  return {
    skip: '',
    hovered: el.matches(':hover'),
    color: cs.color,
    background: cs.backgroundColor,
    at_top: document.documentElement.classList.contains('sep-at-top')
      || !!document.querySelector('.sep-header.sep-at-top'),
  };
})()"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rgb_and_rgba_forms() {
        assert_eq!(
            parse_css_color("rgb(255, 255, 255)"),
            Some((255, 255, 255, 1.0))
        );
        assert_eq!(
            parse_css_color("rgba(255, 255, 255, 0.26)"),
            Some((255, 255, 255, 0.26))
        );
        assert_eq!(
            parse_css_color("rgb(237 235 233 / 50%)"),
            Some((237, 235, 233, 0.5))
        );
        assert_eq!(parse_css_color("transparent"), None);
    }

    #[test]
    fn contrast_math_matches_wcag_reference_points() {
        let white = relative_luminance(255, 255, 255);
        let black = relative_luminance(0, 0, 0);
        assert!((white - 1.0).abs() < 1e-9);
        assert!((black - 0.0).abs() < 1e-9);
        assert!((contrast_ratio(white, black) - 21.0).abs() < 1e-6);
    }

    #[test]
    fn white_on_paper_soft_is_flagged() {
        // 2026-12-30 的实测缺陷：白字（#ffffff）落在不透明浅纸底 --sep-bg-soft（#edebe9）上。
        let sample = json!({
            "skip": "",
            "hovered": true,
            "color": "rgb(255, 255, 255)",
            "background": "rgb(237, 235, 233)",
            "at_top": true,
        });
        let failure = judge(&sample).expect("浅底白字必须被判失败");
        assert_eq!(failure.rule, "contrast/hover");
        assert!(failure.detail.contains("对比度"), "{}", failure.detail);
    }

    #[test]
    fn white_on_translucent_pill_passes() {
        // 修复后的贴顶态：半透明白底 + 白字。
        let sample = json!({
            "skip": "",
            "hovered": true,
            "color": "rgb(255, 255, 255)",
            "background": "rgba(255, 255, 255, 0.26)",
            "at_top": true,
        });
        assert!(judge(&sample).is_none());
    }

    #[test]
    fn dark_text_on_paper_soft_passes() {
        // 非贴顶态：深色正文墨色 + 浅纸底，对比度充足。
        let sample = json!({
            "skip": "",
            "hovered": true,
            "color": "rgb(31, 26, 23)",
            "background": "rgb(237, 235, 233)",
            "at_top": false,
        });
        assert!(judge(&sample).is_none());
    }

    #[test]
    fn skips_when_trigger_or_label_absent() {
        let no_label = json!({ "skip": "no-label" });
        assert!(judge(&no_label).is_none());
        let missing = json!({ "skip": "no-trigger" });
        assert!(judge(&missing).is_none());
    }

    #[test]
    fn hover_not_applied_is_a_failure_so_probe_cannot_silently_pass() {
        let sample = json!({
            "skip": "",
            "hovered": false,
            "color": "rgb(255, 255, 255)",
            "background": "rgba(255, 255, 255, 0.26)",
            "at_top": true,
        });
        let failure = judge(&sample).expect("未进入 hover 必须显式失败");
        assert_eq!(failure.rule, "contrast/hover-not-applied");
    }
}
