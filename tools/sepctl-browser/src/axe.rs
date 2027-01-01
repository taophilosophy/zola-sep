//! axe-core 注入与结果归一化（ARCH §4.5）。
//!
//! 三个要点：
//! 1. **注入必须早于文档解析**：用 `AddScriptToEvaluateOnNewDocument`（chromiumoxide 的
//!    `evaluate_on_new_document`）。导航后再 `evaluate` 会漏掉 axe 需要的初始 DOM 状态，
//!    且导航会清掉之前注入的全局。
//! 2. **`Log.enable` 之外没有第二条路能拿到 CSP 违规**——这句话对 axe 同样成立：
//!    axe 自己在页面里跑，被 CSP 拦掉的注入会让 `axe` 未定义，必须先有 CSP 结论再看 axe。
//! 3. **归一化去重按 `(rule, 第一个 target)`**：同一规则在 6 个视口重复出现只算 1 条，
//!    报告里保留 `occurrences`。否则 allowlist 会被同一批违规灌成上千条。

use serde_json::{Value, json};

/// PRD P0-02 的六个标签。
pub const AXE_TAGS: &[&str] = &[
    "wcag2a",
    "wcag2aa",
    "wcag21a",
    "wcag21aa",
    "wcag22aa",
    "best-practice",
];

/// 一条归一化后的违规。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Violation {
    /// 规则 id（`color-contrast`、`image-alt`…）。
    pub rule: String,
    /// `critical` / `serious` / `moderate` / `minor`。
    pub impact: String,
    /// 标签。
    pub tags: Vec<String>,
    /// 帮助文案。
    pub help: String,
    /// 帮助链接。
    pub help_url: String,
    /// 第一个目标选择器。
    pub target: String,
    /// 出现次数（跨视口/主题累计）。
    pub occurrences: usize,
}

/// axe 的判定阈值。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Threshold {
    /// `critical` 上限。
    pub critical: usize,
    /// `serious` 上限。
    pub serious: usize,
    /// `moderate` 上限。
    pub moderate: usize,
}

impl Default for Threshold {
    fn default() -> Self {
        // PRD P0-02 / N-05：critical = 0、serious = 0、moderate ≤ 5 且每条须登记。
        Self {
            critical: 0,
            serious: 0,
            moderate: 5,
        }
    }
}

impl Threshold {
    /// 从 `--fail-on` 解析。
    ///
    /// * `critical`：只把 critical 当失败；
    /// * `serious`（默认）：critical + serious；
    /// * `any`：全部三档都算失败。
    #[must_use]
    pub fn from_fail_on(value: &str) -> Self {
        match value {
            "critical" => Self {
                critical: 0,
                serious: usize::MAX,
                moderate: usize::MAX,
            },
            "moderate" | "any" => Self {
                critical: 0,
                serious: 0,
                moderate: 0,
            },
            _ => Self::default(),
        }
    }
}

/// 运行 axe 的脚本（导航**之后**执行；axe 本体由 `inject_script` 提前注入）。
#[must_use]
pub fn run_script() -> String {
    let tags = AXE_TAGS
        .iter()
        .map(|tag| format!("\"{tag}\""))
        .collect::<Vec<_>>()
        .join(",");
    format!(
        r#"(async () => {{
  if (typeof axe === "undefined") {{ return {{ ok: false, reason: "axe-not-loaded", violations: [] }}; }}
  try {{
    const result = await axe.run(document, {{
      runOnly: {{ type: "tag", values: [{tags}] }},
      resultTypes: ["violations"],
      reporter: "v2"
    }});
    return {{ ok: true, reason: "", violations: result.violations }};
  }} catch (error) {{
    return {{ ok: false, reason: "axe-error: " + String(error), violations: [] }};
  }}
}})()"#
    )
}

/// 注入脚本的内容：axe 本体 + 一个"已注入"标记。
///
/// 标记用于区分"注入失败"与"页面没有违规"——两者在报告里长得一样，但含义天差地别。
#[must_use]
pub fn inject_script(axe_source: &str) -> String {
    format!("window.__sepAxeInjected = true;\n{axe_source}")
}

/// 把 axe 的原始结果归一化。
///
/// 输入是 `axe.run(...).violations`（数组）；输出按 `(rule, 第一个 target)` 去重、
/// 跨多次运行累计 `occurrences`。
#[must_use]
pub fn normalize(values: &[Value]) -> Vec<Violation> {
    let mut out: Vec<Violation> = Vec::new();
    for value in values {
        let rule = value
            .get("id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let impact = value
            .get("impact")
            .and_then(Value::as_str)
            .unwrap_or("minor")
            .to_string();
        let tags = value
            .get("tags")
            .and_then(Value::as_array)
            .map_or_default(|items| {
                items
                    .iter()
                    .filter_map(|item| item.as_str().map(ToString::to_string))
                    .collect::<Vec<_>>()
            });
        let help = value
            .get("help")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let help_url = value
            .get("helpUrl")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let nodes = value
            .get("nodes")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        if nodes.is_empty() {
            out.push(Violation {
                rule,
                impact,
                tags,
                help,
                help_url,
                target: String::new(),
                occurrences: 1,
            });
            continue;
        }
        for node in nodes {
            let target = node
                .get("target")
                .and_then(Value::as_array)
                .map_or_default(|items| {
                    items
                        .iter()
                        .filter_map(|item| item.as_str())
                        .collect::<Vec<_>>()
                        .join(" ")
                });
            if let Some(existing) = out
                .iter_mut()
                .find(|item| item.rule == rule && item.target == target)
            {
                existing.occurrences = existing.occurrences.saturating_add(1);
                continue;
            }
            out.push(Violation {
                rule: rule.clone(),
                impact: impact.clone(),
                tags: tags.clone(),
                help: help.clone(),
                help_url: help_url.clone(),
                target,
                occurrences: 1,
            });
        }
    }
    out.sort();
    out
}

/// 按 severity 统计。
#[must_use]
pub fn count_by_impact(violations: &[Violation], impact: &str) -> usize {
    violations
        .iter()
        .filter(|violation| violation.impact == impact)
        .count()
}

/// 是否超出阈值。
#[must_use]
pub fn exceeds(violations: &[Violation], threshold: Threshold) -> bool {
    count_by_impact(violations, "critical") > threshold.critical
        || count_by_impact(violations, "serious") > threshold.serious
        || count_by_impact(violations, "moderate") > threshold.moderate
}

/// 序列化进报告。
#[must_use]
pub fn to_json(violations: &[Violation]) -> Value {
    json!({
        "critical": count_by_impact(violations, "critical"),
        "serious": count_by_impact(violations, "serious"),
        "moderate": count_by_impact(violations, "moderate"),
        "minor": count_by_impact(violations, "minor"),
        "items": violations.iter().map(|violation| json!({
            "rule": violation.rule,
            "impact": violation.impact,
            "tags": violation.tags,
            "help": violation.help,
            "help_url": violation.help_url,
            "target": violation.target,
            "occurrences": violation.occurrences,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<Value> {
        vec![json!({
            "id": "image-alt",
            "impact": "critical",
            "tags": ["wcag2a", "wcag111"],
            "help": "图片必须有替代文本",
            "helpUrl": "https://dequeuniversity.com/rules/axe/4.14/image-alt",
            "nodes": [
                { "target": ["img"] },
                { "target": ["img.hero"] }
            ]
        })]
    }

    #[test]
    fn normalisation_dedupes_by_rule_and_target() {
        let first = normalize(&sample());
        assert_eq!(first.len(), 2, "两个不同 target 各一条");
        let again = normalize(&sample());
        let mut merged = first.clone();
        for violation in again {
            if let Some(existing) = merged
                .iter_mut()
                .find(|item| item.rule == violation.rule && item.target == violation.target)
            {
                existing.occurrences += violation.occurrences;
            }
        }
        assert_eq!(merged[0].occurrences, 2, "跨视口累计");
    }

    #[test]
    fn counts_and_thresholds() {
        let violations = normalize(&sample());
        assert_eq!(count_by_impact(&violations, "critical"), 2);
        assert!(
            exceeds(&violations, Threshold::default()),
            "critical 必须为 0"
        );
        // 只关心 critical 的阈值下，"critical 超了"仍然失败
        assert!(exceeds(&violations, Threshold::from_fail_on("critical")));
        // 没有违规时任何阈值都通过
        assert!(!exceeds(&[], Threshold::from_fail_on("any")));
    }

    #[test]
    fn moderate_budget_is_five() {
        let threshold = Threshold::default();
        assert_eq!(threshold.moderate, 5);
        let mut violations = Vec::new();
        for index in 0..6 {
            violations.push(Violation {
                rule: "region".to_string(),
                impact: "moderate".to_string(),
                tags: Vec::new(),
                help: String::new(),
                help_url: String::new(),
                target: format!("#n{index}"),
                occurrences: 1,
            });
        }
        assert!(exceeds(&violations, threshold), "6 条 moderate 超预算");
        violations.pop();
        assert!(!exceeds(&violations, threshold), "5 条仍在预算内");
    }

    #[test]
    fn run_script_lists_all_six_tags() {
        let script = run_script();
        for tag in AXE_TAGS {
            assert!(script.contains(tag), "缺标签 {tag}");
        }
        assert!(script.contains("axe.run"));
        assert_eq!(AXE_TAGS.len(), 6);
    }

    #[test]
    fn inject_script_marks_the_global() {
        let injected = inject_script("/* axe source */");
        assert!(injected.contains("__sepAxeInjected"));
        assert!(injected.contains("axe source"));
    }

    #[test]
    fn json_shape() {
        let json = to_json(&normalize(&sample()));
        assert_eq!(json["critical"], json!(2));
        assert_eq!(json["items"][0]["rule"], json!("image-alt"));
        assert_eq!(json["items"][0]["occurrences"], json!(1));
    }
}
