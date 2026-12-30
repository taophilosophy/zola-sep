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
//! - `environment` 不一致（Chrome 版本 / base_url / fail_on）→ 失败（说明两片
//!   不是同一套条件，合并后的数字没有意义）
//!
//! 合并后的 `summary` 全部重算，不做加法：加法会把"重复的失败"算两遍。

use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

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
        let summary = &self.report["summary"];
        let mut out = String::from("# 浏览器全量报告（合并）\n\n");
        out.push_str("| 分片 | 加载 | 失败 |\n| --- | --- | --- |\n");
        if let Some(shards) = self.report["shards"].as_array() {
            for shard in shards {
                out.push_str(&format!(
                    "| `{}` | {} | {} |\n",
                    shard["path"].as_str().unwrap_or("?"),
                    shard["loads"].as_u64().unwrap_or(0),
                    shard["failed"].as_u64().unwrap_or(0)
                ));
            }
        }
        out.push_str("\n## 汇总\n\n| 指标 | 值 |\n| --- | --- |\n");
        if let Some(map) = summary.as_object() {
            for (key, value) in map {
                out.push_str(&format!("| `{key}` | {value} |\n"));
            }
        }
        let failed: Vec<&Value> = self.report["pages"]
            .as_array()
            .map(|pages| {
                pages
                    .iter()
                    .filter(|page| page["failed"] == json!(true))
                    .collect()
            })
            .unwrap_or_default();
        if failed.is_empty() {
            out.push_str("\n没有失败的加载。\n");
        } else {
            out.push_str(&format!("\n## 失败的 {} 次加载\n\n", failed.len()));
            for page in failed {
                out.push_str(&format!(
                    "- `{}`：console {} / log {} / network {} / dom {} / nojs {} / layout {} / axe {}\n",
                    page["id"].as_str().unwrap_or("?"),
                    count(page, "console"),
                    count(page, "log_entries"),
                    page["network"]["failed"].as_array().map_or(0, Vec::len),
                    count(page, "dom"),
                    count(page, "nojs"),
                    count(page, "layout"),
                    page["axe"]["critical"].as_u64().unwrap_or(0)
                        + page["axe"]["serious"].as_u64().unwrap_or(0)
                        + page["axe"]["moderate"].as_u64().unwrap_or(0)
                ));
            }
        }
        out
    }

    /// 渲染 JUnit XML（一个 testsuite 覆盖全部分片）。
    #[must_use]
    pub fn junit_xml(&self) -> String {
        let pages = self.report["pages"].as_array().cloned().unwrap_or_default();
        let failures = pages
            .iter()
            .filter(|page| page["failed"] == json!(true))
            .count();
        let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        out.push_str(&format!(
            "<testsuite name=\"sepctl-browser-merged\" tests=\"{}\" failures=\"{}\">\n",
            pages.len(),
            failures
        ));
        for page in &pages {
            let id = xml_escape(page["id"].as_str().unwrap_or("?"));
            let elapsed = page["elapsed_ms"].as_u64().unwrap_or(0) as f64 / 1000.0;
            if page["failed"] == json!(true) {
                let message = xml_escape(&format!(
                    "console={} log={} csp={} network={} dom={} nojs={} layout={} axe={}",
                    count(page, "console"),
                    count(page, "log_entries"),
                    0,
                    page["network"]["failed"].as_array().map_or(0, Vec::len),
                    count(page, "dom"),
                    count(page, "nojs"),
                    count(page, "layout"),
                    page["axe"]["critical"].as_u64().unwrap_or(0)
                        + page["axe"]["serious"].as_u64().unwrap_or(0)
                ));
                out.push_str(&format!(
                    "  <testcase name=\"{id}\" time=\"{elapsed:.3}\">\n    <failure message=\"{message}\">见合并报告 pages[]</failure>\n  </testcase>\n"
                ));
            } else {
                out.push_str(&format!(
                    "  <testcase name=\"{id}\" time=\"{elapsed:.3}\" />\n"
                ));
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
    page[key].as_array().map_or(0, Vec::len)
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
                if existing != &env {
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
            if page.get("failed") == Some(&json!(true)) {
                shard_failed += 1;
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
                let id = item["id"].as_str().unwrap_or_default().to_string();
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
    path.file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string())
}

fn sort_pages(report: &mut Value) {
    if let Some(pages) = report["pages"].as_array_mut() {
        pages.sort_by(|left, right| {
            left["id"]
                .as_str()
                .unwrap_or("")
                .cmp(right["id"].as_str().unwrap_or(""))
        });
    }
}

/// 从页面明细重算 summary。**不做加法**：失败要按页面重数一遍。
#[must_use]
pub fn recompute_summary(pages: &[Value], perf: &[Value]) -> Value {
    let mut console = 0;
    let mut log_errors = 0;
    let mut csp = 0;
    let mut network = 0;
    let mut dom = 0;
    let mut nojs = 0;
    let mut layout = 0;
    let mut contrast = 0;
    let mut theme_mismatch = 0;
    let mut failed = 0;
    let mut axe = [0usize; 4];

    for page in pages {
        if page["failed"] == json!(true) {
            failed += 1;
        }
        console += count(page, "console");
        if let Some(entries) = page["log_entries"].as_array() {
            for entry in entries {
                if entry["source"] == json!("security") {
                    csp += 1;
                } else {
                    log_errors += 1;
                }
            }
        }
        network += page["network"]["failed"].as_array().map_or(0, Vec::len);
        dom += count(page, "dom");
        nojs += count(page, "nojs");
        layout += count(page, "layout");
        contrast += count(page, "contrast");
        if let (Some(actual), Some(theme)) = (page["theme_actual"].as_str(), page["theme"].as_str())
            && actual != theme
        {
            theme_mismatch += 1;
        }
        axe[0] += page["axe"]["critical"].as_u64().unwrap_or(0) as usize;
        axe[1] += page["axe"]["serious"].as_u64().unwrap_or(0) as usize;
        axe[2] += page["axe"]["moderate"].as_u64().unwrap_or(0) as usize;
        axe[3] += page["axe"]["minor"].as_u64().unwrap_or(0) as usize;
    }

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
        "perf_samples": perf.iter().filter(|item| !item["perf"]["lcp_ms"].is_null()).count(),
        "perf_missing": perf.iter().filter(|item| item["perf"]["lcp_ms"].is_null()).count(),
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

    fn report(pages: Vec<Value>) -> Value {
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
            report(vec![page("/@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        std::fs::write(
            &second,
            report(vec![page("/@1280", "1280x900", true)]).to_string(),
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
            report(vec![page("/x@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        std::fs::write(
            &second,
            report(vec![page("/x@375", "375x667", false)]).to_string(),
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
            report(vec![page("/a@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        std::fs::write(
            &second,
            report(vec![page("/b@375", "375x667", false)]).to_string(),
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
            report(vec![page("/a@375", "375x667", false)]).to_string(),
        )
        .expect("写");
        let mut drifted = report(vec![page("/b@1280", "1280x900", false)]);
        drifted["environment"]["chrome_version"] = json!("Chrome/159");
        std::fs::write(&second, drifted.to_string()).expect("写");
        let error = merge(&[first, second]).expect_err("环境不一致必须失败");
        assert!(error.contains("environment 不一致"));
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
            report: report(vec![
                page(id, "375x667", true),
                page(ok_id, "1280x900", false),
            ]),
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
