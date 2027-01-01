//! 合并多份浏览器报告（CI 分片用）。
//!
//! 为什么需要：`browser` 门禁按视口切成两片并行跑，每片各写一份 json/junit。
//! 直接上传两份 junit 会让 PR 页面出现两个互不相关的 testsuite，"全站到底红没红"
//! 还得人去心算；更要紧的是**没人数得清 372 这个总数**——两片各报各的，
//! 少跑一档视口也不会有人发现。
//!
//! 所以合并必须能失败：
//! - 两个分片的视口集合有交集 → 失败（说明分片规则写错了）
//! - 同一 `(route, viewport, theme)` 出现两次 → 失败（说明有片重复跑）
//! - `environment` 不一致（Chrome 主版本 / `base_url` / `fail_on` / `chrome_path` / `mode`）→ 失败
//!   （说明两片不是同一套条件，合并后的数字没有意义）。Chrome 只比较主版本：
//!   GitHub 托管 runner 镜像滚动时，两个并行分片可能拿到同主版本但不同补丁号的 Chrome
//!   （实测 `159.0.8154.112` 与 `159.0.8154.58`），补丁级差异不阻断合并，主版本不同仍拒绝。
//!
//! 合并后的 `summary` 全部重算，不做加法：加法会把"重复的失败"算两遍。

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

/// 把 `u64` 精确转成 `f64`（经十进制字符串解析，结果与标准转换一致且无 `as` 截断）。
fn u64_to_f64(value: u64) -> f64 {
    value.to_string().parse::<f64>().unwrap_or(0.0)
}

/// 页面是否标记为失败（`failed == true`）。
fn is_failed(page: &Value) -> bool {
    page.get("failed") == Some(&Value::Bool(true))
}

/// 取 `page.axe.<key>` 的计数（缺失按 0）。
fn axe_field(page: &Value, key: &str) -> u64 {
    page.get("axe")
        .and_then(|axe| axe.get(key))
        .and_then(Value::as_u64)
        .unwrap_or(0)
}

/// 合并结果。
#[derive(Debug, Clone)]
pub struct Merged {
    /// 合并后的完整报告（结构与单份 `browser-*.json` 一致，另加 `shards`）。
    pub report: Value,
}

impl Merged {
    /// 渲染 Markdown 摘要。
    #[must_use]
    pub fn summary_md(&self) -> String {
        let summary = self.report.get("summary");
        let mut out = String::from("# 浏览器全量报告（合并）\n\n");
        out.push_str("| 分片 | 加载 | 失败 |\n| --- | --- | --- |\n");
        if let Some(shards) = self.report.get("shards").and_then(Value::as_array) {
            for shard in shards {
                let _ = writeln!(
                    out,
                    "| `{}` | {} | {} |",
                    shard.get("path").and_then(Value::as_str).unwrap_or("?"),
                    shard.get("loads").and_then(Value::as_u64).unwrap_or(0),
                    shard.get("failed").and_then(Value::as_u64).unwrap_or(0)
                );
            }
        }
        out.push_str("\n## 汇总\n\n| 指标 | 值 |\n| --- | --- |\n");
        if let Some(map) = summary.and_then(Value::as_object) {
            for (key, value) in map {
                let _ = writeln!(out, "| `{key}` | {value} |");
            }
        }
        let failed: Vec<&Value> = self
            .report
            .get("pages")
            .and_then(Value::as_array)
            .map_or_default(|pages| pages.iter().filter(|page| is_failed(page)).collect());
        if failed.is_empty() {
            out.push_str("\n没有失败的加载。\n");
        } else {
            let _ = writeln!(out, "\n## 失败的 {} 次加载\n", failed.len());
            for page in failed {
                let network_failed = page
                    .get("network")
                    .and_then(|network| network.get("failed"))
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let axe_total = axe_field(page, "critical")
                    .saturating_add(axe_field(page, "serious"))
                    .saturating_add(axe_field(page, "moderate"));
                let _ = writeln!(
                    out,
                    "- `{}`：console {} / log {} / network {} / dom {} / nojs {} / layout {} / axe {}",
                    page.get("id").and_then(Value::as_str).unwrap_or("?"),
                    count(page, "console"),
                    count(page, "log_entries"),
                    network_failed,
                    count(page, "dom"),
                    count(page, "nojs"),
                    count(page, "layout"),
                    axe_total
                );
            }
        }
        out
    }

    /// 渲染 `JUnit` XML（一个 testsuite 覆盖全部分片）。
    #[must_use]
    pub fn junit_xml(&self) -> String {
        let pages = self
            .report
            .get("pages")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let failures = pages.iter().filter(|page| is_failed(page)).count();
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        let _ = writeln!(
            out,
            "<testsuite name=\"sepctl-browser-merged\" tests=\"{}\" failures=\"{}\">",
            pages.len(),
            failures
        );
        for page in &pages {
            let id = xml_escape(page.get("id").and_then(Value::as_str).unwrap_or("?"));
            let elapsed =
                u64_to_f64(page.get("elapsed_ms").and_then(Value::as_u64).unwrap_or(0)) / 1000.0;
            if is_failed(page) {
                let network_failed = page
                    .get("network")
                    .and_then(|network| network.get("failed"))
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
                let axe_total =
                    axe_field(page, "critical").saturating_add(axe_field(page, "serious"));
                let message = xml_escape(&format!(
                    "console={} log={} csp={} network={} dom={} nojs={} layout={} axe={}",
                    count(page, "console"),
                    count(page, "log_entries"),
                    0,
                    network_failed,
                    count(page, "dom"),
                    count(page, "nojs"),
                    count(page, "layout"),
                    axe_total
                ));
                let _ = writeln!(
                    out,
                    "  <testcase name=\"{id}\" time=\"{elapsed:.3}\">\n    <failure message=\"{message}\">见合并报告 pages[]</failure>\n  </testcase>"
                );
            } else {
                let _ = writeln!(out, "  <testcase name=\"{id}\" time=\"{elapsed:.3}\" />");
            }
        }
        out.push_str("</testsuite>\n");
        out
    }
}

/// XML 属性／文本转义（与单份报告 `browser::xml_escape` 同口径，并补 `'`）。
fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

fn count(page: &Value, key: &str) -> usize {
    page.get(key).and_then(Value::as_array).map_or(0, Vec::len)
}

/// 取 Chrome 版本号的主版本（`Chrome/159.0.8154.112` → `159`）。
fn chrome_major(value: &Value) -> Option<&str> {
    value.as_str()?.rsplit('/').next()?.split('.').next()
}

/// 环境等价判定：`chrome_version` 只比主版本，其余字段严格相等。
fn environment_equivalent(left: &Value, right: &Value) -> bool {
    if left == right {
        return true;
    }
    let (Some(left_obj), Some(right_obj)) = (left.as_object(), right.as_object()) else {
        return false;
    };
    if left_obj.len() != right_obj.len() {
        return false;
    }
    for (key, left_value) in left_obj {
        let Some(right_value) = right_obj.get(key) else {
            return false;
        };
        if key == "chrome_version"
            && let (Some(left_major), Some(right_major)) =
                (chrome_major(left_value), chrome_major(right_value))
        {
            if left_major != right_major {
                return false;
            }
            continue;
        }
        if left_value != right_value {
            return false;
        }
    }
    true
}

/// 合并若干报告文件。
///
/// # Errors
///
/// 读不到文件、JSON 结构不符、视口重叠、三元组重复、环境不一致时返回错误。
pub fn merge(paths: &[std::path::PathBuf]) -> Result<Merged, String> {
    if paths.is_empty() {
        return Err("--merge 至少要给一份报告".to_string());
    }
    let mut environment: Option<Value> = None;
    let mut viewports_by_shard: Vec<(String, BTreeSet<String>)> = Vec::new();
    let mut pages: BTreeMap<String, Value> = BTreeMap::new();
    let mut perf: Vec<Value> = Vec::new();
    let mut perf_ids: BTreeSet<String> = BTreeSet::new();
    let mut shards: Vec<Value> = Vec::new();
    let mut seen_viewports: BTreeMap<String, String> = BTreeMap::new();

    for path in paths {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("读不到 {}：{error}", path.display()))?;
        let value: Value = serde_json::from_str(&text)
            .map_err(|error| format!("{} 不是合法 JSON：{error}", path.display()))?;
        let shard_name = file_stem(path);
        let env = value
            .get("environment")
            .cloned()
            .ok_or_else(|| format!("{} 缺 environment", path.display()))?;
        match &environment {
            None => environment = Some(env),
            Some(existing) => {
                if !environment_equivalent(existing, &env) {
                    return Err(format!(
                        "两片的 environment 不一致，合并后的数字没有意义：\n  基准 {}：{}\n  {}：{}",
                        "第一片", existing, shard_name, env
                    ));
                }
            }
        }

        let shard_pages = value
            .get("pages")
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{} 缺 pages 数组", path.display()))?;
        let mut viewports: BTreeSet<String> = BTreeSet::new();
        let mut shard_failed = 0usize;
        for page in shard_pages {
            let id = page
                .get("id")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{} 里有页面缺 id", path.display()))?;
            let viewport = page
                .get("viewport")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("{id} 缺 viewport"))?;
            viewports.insert(viewport.to_string());
            if let Some(previous) = seen_viewports.insert(viewport.to_string(), shard_name.clone())
                && previous != shard_name
            {
                return Err(format!(
                    "视口 {viewport} 同时出现在两个分片（{previous} 与 {shard_name}），分片规则重叠"
                ));
            }
            if is_failed(page) {
                shard_failed = shard_failed.saturating_add(1);
            }
            if pages.insert(id.to_string(), page.clone()).is_some() {
                return Err(format!("页面 {id} 在合并输入里出现了两次"));
            }
        }
        viewports_by_shard.push((shard_name.clone(), viewports));
        if let Some(items) = value.get("perf_pages").and_then(Value::as_array) {
            for item in items {
                // 性能采样不按分片切：每个分片都会采同一批页面。合并时按 id 去重，
                // 否则同一页会被算两次，perf_samples 直接翻倍。
                let id = item
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if perf_ids.insert(id) {
                    perf.push(item.clone());
                }
            }
        }
        shards.push(json!({
            "path": path.display().to_string(),
            "name": shard_name,
            "loads": shard_pages.len(),
            "failed": shard_failed,
        }));
    }

    let pages: Vec<Value> = pages.into_values().collect();
    let summary = recompute_summary(&pages, &perf);
    let mut report = json!({
        "schema": 1,
        "environment": environment.unwrap_or_else(|| json!({})),
        "shards": shards,
        "summary": summary,
        "pages": pages,
        "perf_pages": perf,
    });
    // 排序是稳定报告的前提：同一批输入两次合并必须字节相同，否则 diff 全是噪声。
    sort_pages(&mut report);
    Ok(Merged { report })
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map_or_else(
        || path.display().to_string(),
        |stem| stem.to_string_lossy().to_string(),
    )
}

fn sort_pages(report: &mut Value) {
    if let Some(pages) = report.get_mut("pages").and_then(Value::as_array_mut) {
        pages.sort_by(|left, right| {
            left.get("id")
                .and_then(Value::as_str)
                .unwrap_or("")
                .cmp(right.get("id").and_then(Value::as_str).unwrap_or(""))
        });
    }
}

/// 从页面明细重算 summary。**不做加法**：失败要按页面重数一遍。
#[must_use]
pub fn recompute_summary(pages: &[Value], perf: &[Value]) -> Value {
    let mut console = 0usize;
    let mut log_errors = 0usize;
    let mut csp = 0usize;
    let mut network = 0usize;
    let mut dom = 0usize;
    let mut nojs = 0usize;
    let mut layout = 0usize;
    let mut contrast = 0usize;
    let mut theme_mismatch = 0usize;
    let mut failed = 0usize;
    let mut axe = [0u64; 4];

    for page in pages {
        if is_failed(page) {
            failed = failed.saturating_add(1);
        }
        console = console.saturating_add(count(page, "console"));
        if let Some(entries) = page.get("log_entries").and_then(Value::as_array) {
            for entry in entries {
                if entry.get("source").and_then(Value::as_str) == Some("security") {
                    csp = csp.saturating_add(1);
                } else {
                    log_errors = log_errors.saturating_add(1);
                }
            }
        }
        network = network.saturating_add(
            page.get("network")
                .and_then(|value| value.get("failed"))
                .and_then(Value::as_array)
                .map_or(0, Vec::len),
        );
        dom = dom.saturating_add(count(page, "dom"));
        nojs = nojs.saturating_add(count(page, "nojs"));
        layout = layout.saturating_add(count(page, "layout"));
        contrast = contrast.saturating_add(count(page, "contrast"));
        if let (Some(actual), Some(theme)) = (
            page.get("theme_actual").and_then(Value::as_str),
            page.get("theme").and_then(Value::as_str),
        ) && actual != theme
        {
            theme_mismatch = theme_mismatch.saturating_add(1);
        }
        axe[0] = axe[0].saturating_add(axe_field(page, "critical"));
        axe[1] = axe[1].saturating_add(axe_field(page, "serious"));
        axe[2] = axe[2].saturating_add(axe_field(page, "moderate"));
        axe[3] = axe[3].saturating_add(axe_field(page, "minor"));
    }

    let lcp_at = |item: &Value| -> Option<bool> {
        item.get("perf")
            .and_then(|perf| perf.get("lcp_ms"))
            .map(Value::is_null)
    };
    let perf_samples = perf
        .iter()
        .filter(|item| lcp_at(item) == Some(false))
        .count();
    let perf_missing = perf
        .iter()
        .filter(|item| lcp_at(item) != Some(false))
        .count();

    json!({
        "loads": pages.len(),
        "failed": failed,
        "console": console,
        "log_errors": log_errors,
        "csp_violations": csp,
        "network_failed": network,
        "dom_failed": dom,
        "nojs_failed": nojs,
        "layout_failed": layout,
        "contrast_failed": contrast,
        "theme_mismatch": theme_mismatch,
        "perf_samples": perf_samples,
        "perf_missing": perf_missing,
        "axe_critical": axe[0],
        "axe_serious": axe[1],
        "axe_moderate": axe[2],
        "axe_minor": axe[3],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(id: &str, viewport: &str, failed: bool) -> Value {
        json!({
            "id": id, "route": "/", "viewport": viewport, "theme": "light",
            "requests": 1, "elapsed_ms": 10, "navigation_error": null,
            "console": [], "log_entries": [], "exceptions": [],
            "network": { "failed": [] }, "dom": [], "nojs": [], "layout": [],
            "axe": { "critical": 0, "serious": 0, "moderate": 0, "minor": 0, "items": [] },
            "axe_ran": true, "axe_allowed": 0, "theme_actual": "light",
            "failed": failed,
        })
    }

    fn report(pages: &[Value]) -> Value {
        json!({
            "schema": 1,
            "environment": { "chrome_version": "Chrome/158", "base_url": "http://127.0.0.1:8899/", "fail_on": "serious" },
            "summary": {},
            "pages": pages,
            "perf_pages": [],
        })
    }

    #[test]
    fn merges_two_disjoint_shards() {
        let dir = std::env::temp_dir().join(format!("sepctl-merge-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let first = dir.join("mobile.json");
        let second = dir.join("desktop.json");
        std::fs::write(
            &first,
            report(&[page("/@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        std::fs::write(
            &second,
            report(&[page("/@1280", "1280x900", true)]).to_string(),
        )
        .expect("写");
        let merged = merge(&[first, second]).expect("应能合并");
        assert_eq!(merged.report["summary"]["loads"], json!(2));
        assert_eq!(merged.report["summary"]["failed"], json!(1));
        // 分片各自带同一批空 perf 页时，合并后不能重复计。
        assert_eq!(
            merged.report["perf_pages"].as_array().map(Vec::len),
            Some(0)
        );
        assert_eq!(merged.report["shards"].as_array().map(Vec::len), Some(2));
        assert!(merged.junit_xml().contains("failures=\"1\""));
        let md = merged.summary_md();
        assert!(md.contains("mobile"));
        assert!(md.contains("失败的 1 次加载"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_duplicate_triples() {
        let dir = std::env::temp_dir().join(format!("sepctl-merge-dup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let first = dir.join("a.json");
        let second = dir.join("b.json");
        std::fs::write(
            &first,
            report(&[page("/x@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        std::fs::write(
            &second,
            report(&[page("/x@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        let error = merge(&[first, second]).expect_err("重复三元组必须失败");
        assert!(error.contains("出现了两次") || error.contains("分片规则重叠"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_overlapping_viewports() {
        let dir = std::env::temp_dir().join(format!("sepctl-merge-vp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let first = dir.join("a.json");
        let second = dir.join("b.json");
        std::fs::write(
            &first,
            report(&[page("/a@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        std::fs::write(
            &second,
            report(&[page("/b@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        let error = merge(&[first, second]).expect_err("视口重叠必须失败");
        assert!(error.contains("分片规则重叠"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn rejects_environment_drift() {
        let dir = std::env::temp_dir().join(format!("sepctl-merge-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let first = dir.join("a.json");
        let second = dir.join("b.json");
        std::fs::write(
            &first,
            report(&[page("/a@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        let mut drifted = report(&[page("/b@1280", "1280x900", false)]);
        drifted["environment"]["chrome_version"] = json!("Chrome/159");
        std::fs::write(&second, drifted.to_string()).expect("写");
        let error = merge(&[first, second]).expect_err("环境不一致必须失败");
        assert!(error.contains("environment 不一致"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn accepts_chrome_patch_drift_within_same_major() {
        let dir =
            std::env::temp_dir().join(format!("sepctl-merge-env-patch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("建临时目录");
        let first = dir.join("a.json");
        let second = dir.join("b.json");
        std::fs::write(
            &first,
            report(&[page("/a@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        let mut patched = report(&[page("/b@1280", "1280x900", false)]);
        patched["environment"]["chrome_version"] = json!("Chrome/158.0.8154.112");
        std::fs::write(&second, patched.to_string()).expect("写");
        let merged = merge(&[first, second]).expect("同主版本补丁差异不应失败");
        assert_eq!(
            merged.report["shards"]
                .as_array()
                .map_or(0, std::vec::Vec::len),
            2
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn summary_counts_log_and_csp_separately() {
        let mut failing = page("/x@375", "375x667", true);
        failing["log_entries"] = json!([
            { "source": "security", "level": "error", "text": "csp" },
            { "source": "network", "level": "error", "text": "404" }
        ]);
        let summary = recompute_summary(&[failing], &[]);
        assert_eq!(summary["csp_violations"], json!(1));
        assert_eq!(summary["log_errors"], json!(1));
    }

    #[test]
    fn xml_escape_escapes_markup_characters() {
        assert_eq!(
            xml_escape("a&b<c>d\"e'f"),
            "a&amp;b&lt;c&gt;d&quot;e&apos;f"
        );
    }

    #[test]
    fn junit_xml_escapes_attributes_and_remains_parseable() {
        let id = "/a&b<c>\"d'e@375";
        let ok_id = "ok&<>\"'";
        let merged = Merged {
            report: report(&[page(id, "375x667", true), page(ok_id, "1280x900", false)]),
        };
        let xml = merged.junit_xml();
        assert!(
            xml.contains("name=\"/a&amp;b&lt;c&gt;&quot;d&apos;e@375\""),
            "{xml}"
        );
        assert!(
            xml.contains("name=\"ok&amp;&lt;&gt;&quot;&apos;\""),
            "{xml}"
        );
        assert!(!xml.contains("name=\"/a&b<c>"), "{xml}");
        assert!(xml.starts_with("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<testsuite "));
        assert!(xml.ends_with("</testsuite>\n"));
        assert_eq!(xml.matches("<testcase ").count(), 2);
        assert_eq!(xml.matches("</testcase>").count(), 1);
        // 用解析器确认转义后的属性能还原为原始 id，而不是截断或产生额外节点。
        let document = scraper::Html::parse_document(&xml);
        let case_selector = scraper::Selector::parse("testcase").expect("testcase selector");
        let names: Vec<String> = document
            .select(&case_selector)
            .map(|node| node.value().attr("name").unwrap_or_default().to_string())
            .collect();
        assert_eq!(names, vec![id.to_string(), ok_id.to_string()]);
        let failure_selector = scraper::Selector::parse("failure").expect("failure selector");
        let message = document
            .select(&failure_selector)
            .next()
            .and_then(|node| node.value().attr("message").map(str::to_string))
            .expect("failure message");
        assert_eq!(
            message,
            "console=0 log=0 csp=0 network=0 dom=0 nojs=0 layout=0 axe=0"
        );
    }
}
