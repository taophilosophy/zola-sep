//! 布局断言：横向溢出（DoD #10）。
//!
//! 为什么单独成段而不并进 DOM 结构断言：DOM 断言读的是**静态 HTML**，
//! 而溢出是排版结果——同样的 HTML 在 375 宽会溢出、在 1920 宽不会。
//! 只有跑过布局的浏览器能回答，所以它的证据来源是 L3 脚本量出的
//! `scrollWidth`，与 DOM/axe 都不同源。
//!
//! 只查横向：纵向滚动是正常阅读行为，横向溢出才是移动端真正的破版
//! （内容被裁掉、用户被迫左右拖动）。容差 1 px 是因为 `scrollWidth`
//! 会按设备像素比取整，亚像素舍入会稳定地造出 1 px 假红。
//!
//! 基准必须是 `documentElement.clientWidth`（布局视口），**不能是
//! `window.innerWidth`**：移动模拟下内容超宽时 Chrome 会把视觉视口缩到
//! 能容纳内容，375 视口的页面实测 innerWidth 报 758，于是
//! `scrollWidth <= innerWidth` 永远成立，断言永久假绿。

/// 横向溢出的容差（CSS 像素）。
pub const OVERFLOW_TOLERANCE_PX: u64 = 1;

/// 一条布局失败。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutFailure {
    /// 判定码。
    pub rule: &'static str,
    /// 细节，直接进报告。
    pub detail: String,
}

impl LayoutFailure {
    /// 序列化为报告里的形状。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({ "rule": self.rule, "detail": self.detail })
    }
}

/// L3 脚本量出的三个数。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Metrics {
    /// `document.documentElement.clientWidth`（布局视口宽度）。
    pub client_width: u64,
    /// `document.documentElement.scrollWidth`。
    pub html_scroll_width: u64,
    /// `document.body.scrollWidth`。
    pub body_scroll_width: u64,
}

/// 判定是否横向溢出。`html` 与 `body` 都要测：只测 `html` 会漏掉
/// `body { overflow-x: hidden }` 把溢出藏起来、内容实际被裁掉的情形。
#[must_use]
pub fn assertions(metrics: Metrics) -> Vec<LayoutFailure> {
    let limit = metrics.client_width.saturating_add(OVERFLOW_TOLERANCE_PX);
    let mut failures = Vec::new();
    if metrics.html_scroll_width > limit {
        failures.push(LayoutFailure {
            rule: "layout/html-overflow",
            detail: format!(
                "html.scrollWidth {} > 布局视口 {}（超出 {} px）",
                metrics.html_scroll_width,
                metrics.client_width,
                metrics
                    .html_scroll_width
                    .saturating_sub(metrics.client_width)
            ),
        });
    }
    if metrics.body_scroll_width > limit {
        failures.push(LayoutFailure {
            rule: "layout/body-overflow",
            detail: format!(
                "body.scrollWidth {} > 布局视口 {}（超出 {} px）",
                metrics.body_scroll_width,
                metrics.client_width,
                metrics
                    .body_scroll_width
                    .saturating_sub(metrics.client_width)
            ),
        });
    }
    failures
}

/// 从 L3 脚本的返回值里取布局度量。字段缺失返回 `None`——那意味着
/// 脚本没跑到量测（例如 `--no-js`、文档未完成解析），不能当成"没有溢出"。
#[must_use]
pub fn from_l3(value: &serde_json::Value) -> Option<Metrics> {
    let layout = value.get("layout")?;
    Some(Metrics {
        client_width: layout.get("clientWidth")?.as_u64()?,
        html_scroll_width: layout.get("htmlScrollWidth")?.as_u64()?,
        body_scroll_width: layout.get("bodyScrollWidth")?.as_u64()?,
    })
}

/// L3 跳过布局量测的原因（`docComplete=false`）；量测正常时返回 `None`。
///
/// 2026-12-24 全量扫描实测：文档停在 `readyState=interactive` 时 `scrollWidth`
/// 只是中间态，会把「尚未解析完」误判成「横向溢出」（`/en/s/science-big-data/`
/// 报 71 px，三次 `readyState=complete` 定向复测均为 0）。这类负载必须显式登记
/// 为「布局未判定」，既不算通过、也不算站点缺陷。
#[must_use]
pub fn skipped_reason(value: &serde_json::Value) -> Option<String> {
    if value
        .get("docComplete")
        .and_then(serde_json::Value::as_bool)
        == Some(false)
    {
        let reason = value
            .get("reason")
            .and_then(serde_json::Value::as_str)
            .filter(|text| !text.is_empty())
            .unwrap_or("readyState");
        return Some(format!("layout/skipped: 文档未完成解析（{reason}）"));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(viewport: u64, html: u64, body: u64) -> Metrics {
        Metrics {
            client_width: viewport,
            html_scroll_width: html,
            body_scroll_width: body,
        }
    }

    #[test]
    fn exact_fit_passes() {
        assert_eq!(
            assertions(metrics(375, 375, 375)),
            Vec::<LayoutFailure>::new()
        );
    }

    #[test]
    fn one_pixel_rounding_passes() {
        // 设备像素比取整会稳定造出 1 px 差；这不是破版。
        assert_eq!(
            assertions(metrics(375, 376, 376)),
            Vec::<LayoutFailure>::new()
        );
    }

    #[test]
    fn two_pixels_overflow_fails() {
        let failures = assertions(metrics(375, 377, 375));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].rule, "layout/html-overflow");
        assert!(failures[0].detail.contains("超出 2 px"));
    }

    #[test]
    fn body_overflow_is_reported_separately() {
        // body 溢出而 html 不溢出，说明溢出被藏在 body 里，同样要报。
        let failures = assertions(metrics(768, 768, 900));
        assert_eq!(failures.len(), 1);
        assert_eq!(failures[0].rule, "layout/body-overflow");
    }

    #[test]
    fn both_can_fail_together() {
        assert_eq!(assertions(metrics(375, 800, 800)).len(), 2);
    }

    #[test]
    fn visual_viewport_widening_is_not_an_excuse() {
        // 移动模拟下 innerWidth 会被撑大（实测 375 → 758）。断言只认布局视口，
        // 所以这一组必须失败——否则这个门禁永远不会红。
        assert_eq!(assertions(metrics(375, 758, 750)).len(), 2);
    }

    #[test]
    fn missing_fields_are_not_a_pass() {
        let value = serde_json::json!({ "ok": true });
        assert!(from_l3(&value).is_none(), "缺字段必须返回 None");
        let value = serde_json::json!({ "layout": { "clientWidth": 375 } });
        assert!(from_l3(&value).is_none(), "部分缺字段同样返回 None");
    }

    #[test]
    fn parses_full_metrics() {
        let value = serde_json::json!({
            "ok": true,
            "layout": { "clientWidth": 375, "htmlScrollWidth": 375, "bodyScrollWidth": 376 }
        });
        assert_eq!(
            from_l3(&value),
            Some(Metrics {
                client_width: 375,
                html_scroll_width: 375,
                body_scroll_width: 376,
            })
        );
    }

    #[test]
    fn skips_layout_when_document_not_complete() {
        // 2026-12-24 实测：readyState 停在 interactive 时量为中间态，会把
        // 「尚未解析完」误判成「横向溢出」。这类负载必须登记为跳过。
        let value = serde_json::json!({
            "ok": false,
            "docComplete": false,
            "reason": "readyState",
        });
        let reason = skipped_reason(&value).expect("未完成解析必须返回跳过原因");
        assert!(reason.contains("文档未完成解析"), "{reason}");
        assert!(reason.contains("readyState"), "{reason}");
        assert!(from_l3(&value).is_none(), "跳过时不得给出布局度量");
    }

    #[test]
    fn complete_document_measures_normally() {
        let value = serde_json::json!({
            "ok": true,
            "docComplete": true,
            "layout": { "clientWidth": 390, "htmlScrollWidth": 390, "bodyScrollWidth": 390 }
        });
        assert!(skipped_reason(&value).is_none(), "完成解析不得判为跳过");
        assert_eq!(
            assertions(from_l3(&value).expect("应有度量")),
            Vec::<LayoutFailure>::new()
        );
    }

    #[test]
    fn missing_doc_complete_flag_is_not_skipped() {
        // 旧报告 / `--no-js` 等没有该标记的情形按原语义处理，不因缺字段静默跳过。
        let value = serde_json::json!({ "ok": true, "layout": { "clientWidth": 390, "htmlScrollWidth": 400, "bodyScrollWidth": 400 } });
        assert!(skipped_reason(&value).is_none());
        assert_eq!(assertions(from_l3(&value).expect("应有度量")).len(), 2);
    }
}
