//! 性能采集（ARCH §4.6）。
//!
//! 三条硬约束，都是"换个写法就测不到"的那种：
//!
//! 1. **`Performance.getMetrics` 给不了 LCP/TBT**：它只有 `TaskDuration` /
//!    `ScriptDuration` 这类累计值，无法还原长任务分布与最大内容绘制时刻。
//!    唯一可行的取法是 `PerformanceObserver` + `addScriptToEvaluateOnNewDocument`。
//! 2. **观测器必须在文档解析前注册**：LCP 发生在首屏，导航后再 `evaluate` 注册
//!    观测器，buffered 也补不回"观测器创建前已 finalized 的候选"。
//! 3. **CLS 用稳定窗口，不用固定 5 s**：`MathJax` 页等 5 s 是白等（每秒都在跑长任务），
//!    普通页等 5 s 又会让整个矩阵慢一倍。判据是「连续 1000 ms 无新增 layout-shift
//!    且无 longtask」，上限 5000 ms（ARCH §4.6）。
//!
//! 采样必须**串行**：并发会让同一台机器的 CPU 争抢直接反映成 TBT 虚高，
//! 那不是站点的性能，是测量方式的性能。

use serde_json::{Value, json};

/// 判定 CLS 稳定所需的静默窗口（毫秒）。
pub const IDLE_MS: u64 = 1000;
/// 稳定窗口的上限（毫秒）。
pub const CAP_MS: u64 = 5000;

/// 一次性能采样。
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PerfSample {
    /// LCP（毫秒）。`None` = 观测不到（无内容绘制或观测器未装上）。
    pub lcp_ms: Option<f64>,
    /// CLS（`!hadRecentInput` 的 value 累加）。
    pub cls: f64,
    /// TBT（`Σ max(0, duration − 50)`，毫秒）。
    pub tbt_ms: f64,
    /// 观测到的长任务数。
    pub long_tasks: usize,
    /// 观测到的布局位移条数。
    pub shifts: usize,
    /// 稳定窗口实际等了多久（毫秒）。
    pub window_ms: u64,
    /// 节流条件（`slow4g+cpu4x` / `none`）。
    pub throttle: String,
}

/// 注入到每个新文档的观测器。
///
/// 结果写在 `window.__sepctl_perf`，`collect_script` 读回。观测器自己绝不抛错：
/// 某个条目类型在旧 Chrome 上不支持时，其余指标仍要能测。
#[must_use]
pub fn observer_script() -> String {
    r"(() => {
  const perf = { lcp: 0, cls: 0, longTasks: [], shifts: 0 };
  window.__sepctl_perf = perf;
  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        if (entry.startTime > perf.lcp) perf.lcp = entry.startTime;
      }
    }).observe({ type: 'largest-contentful-paint', buffered: true });
  } catch (error) { /* 旧内核不支持 LCP：留 null */ }
  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        if (!entry.hadRecentInput) { perf.cls += entry.value; perf.shifts += 1; }
      }
    }).observe({ type: 'layout-shift', buffered: true });
  } catch (error) { /* 同上 */ }
  try {
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) {
        perf.longTasks.push({ start: entry.startTime, d: entry.duration });
      }
    }).observe({ type: 'longtask', buffered: true });
  } catch (error) { /* 同上 */ }
})();"
        .to_string()
}

/// 读回并计算 LCP / CLS / TBT；内部等待 CLS 稳定窗口。
///
/// 返回 `{ok, lcp, cls, tbt, long_tasks, shifts, window_ms}`；`ok=false` 表示
/// 观测器没装上（注入失败），由调用方记成"采样缺失"而不是 0 分。
#[must_use]
pub fn collect_script() -> String {
    format!(
        r#"(async () => {{
  const perf = window.__sepctl_perf;
  if (!perf) return {{ ok: false, reason: "observer_missing" }};
  const idle = {IDLE_MS};
  const cap = {CAP_MS};
  const started = performance.now();
  let lastCount = -1;
  let lastChange = started;
  while (true) {{
    const count = perf.shifts + perf.longTasks.length;
    if (count !== lastCount) {{ lastCount = count; lastChange = performance.now(); }}
    if (performance.now() - lastChange >= idle) break;
    if (performance.now() - started >= cap) break;
    await new Promise((resolve) => setTimeout(resolve, 100));
  }}
  const tbt = perf.longTasks.reduce((sum, task) => sum + Math.max(0, task.d - 50), 0);
  return {{
    ok: true,
    lcp: perf.lcp || null,
    cls: perf.cls,
    tbt,
    long_tasks: perf.longTasks.length,
    shifts: perf.shifts,
    window_ms: Math.round(performance.now() - started),
  }};
}})()"#
    )
}

/// 渲染健全性探针：页面到底加载了几张样式表、几处样式被 404、几张图坏掉。
///
/// 为什么需要：视觉回归最危险的失效不是"截图变了"，而是**截图根本没渲染**——
/// 若产物用线上 `base_url` 构建而本地服务它，`<link rel=stylesheet>` 全指向线上，
/// 取不到样式，截出来是一张无样式裸 HTML；它照样有像素、有体积、有差异，
/// 看起来"跑通了"。这个探针把那类假绿变成显式错误。
#[must_use]
pub fn render_probe_script() -> &'static str {
    r#"(() => {
  const sheets = Array.from(document.styleSheets);
  const loaded = sheets.filter((sheet) => {
    try { return sheet.cssRules.length > 0; } catch (error) { return true; }
  }).length;
  const images = Array.from(document.images);
  const brokenImages = images.filter((image) => image.complete && image.naturalWidth === 0).length;
  const cssLinks = Array.from(document.querySelectorAll('link[rel="stylesheet"]'));
  const crossOrigin = cssLinks.filter((link) => {
    try { return new URL(link.href, location.href).origin !== location.origin; }
    catch (error) { return true; }
  }).length;
  return { sheets: sheets.length, loaded, cssLinks: cssLinks.length, crossOrigin, brokenImages, images: images.length };
})()"#
}

/// 解析 `collect_script` 的返回值。
#[must_use]
pub fn parse(value: &Value, throttle: &str) -> Option<PerfSample> {
    if !value["ok"].as_bool().unwrap_or(false) {
        return None;
    }
    Some(PerfSample {
        lcp_ms: value["lcp"].as_f64(),
        cls: value["cls"].as_f64().unwrap_or_default(),
        tbt_ms: value["tbt"].as_f64().unwrap_or_default(),
        long_tasks: usize::try_from(value["long_tasks"].as_u64().unwrap_or_default())
            .unwrap_or(usize::MAX),
        shifts: usize::try_from(value["shifts"].as_u64().unwrap_or_default()).unwrap_or(usize::MAX),
        window_ms: value["window_ms"].as_u64().unwrap_or_default(),
        throttle: throttle.to_string(),
    })
}

/// 序列化为报告 JSON。
#[must_use]
pub fn to_json(sample: &PerfSample) -> Value {
    json!({
        "lcp_ms": sample.lcp_ms,
        "cls": sample.cls,
        "tbt_ms": sample.tbt_ms,
        "long_tasks": sample.long_tasks,
        "shifts": sample.shifts,
        "window_ms": sample.window_ms,
        "throttle": sample.throttle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scripts_are_well_formed_and_carry_the_window() {
        let observer = observer_script();
        assert!(observer.contains("largest-contentful-paint"));
        assert!(observer.contains("layout-shift"));
        assert!(observer.contains("longtask"));
        assert!(observer.contains("__sepctl_perf"));

        let collect = collect_script();
        assert!(collect.contains("1000"));
        assert!(collect.contains("5000"));
        assert!(collect.contains("hadRecentInput") || observer.contains("hadRecentInput"));
    }

    #[test]
    fn parse_rejects_failed_observer() {
        let missing = json!({ "ok": false, "reason": "observer_missing" });
        assert_eq!(parse(&missing, "none"), None);
    }

    #[test]
    fn parse_reads_all_metrics_and_keeps_null_lcp() {
        let value = json!({
            "ok": true, "lcp": 123.5, "cls": 0.04, "tbt": 88.0,
            "long_tasks": 3, "shifts": 2, "window_ms": 1002.0,
        });
        let sample = parse(&value, "slow4g+cpu4x").expect("ok=true 必须解析成功");
        assert_eq!(sample.lcp_ms, Some(123.5));
        assert!((sample.cls - 0.04).abs() < f64::EPSILON);
        assert!((sample.tbt_ms - 88.0).abs() < f64::EPSILON);
        assert_eq!(sample.long_tasks, 3);
        assert_eq!(sample.shifts, 2);
        assert_eq!(sample.throttle, "slow4g+cpu4x");

        let no_lcp = json!({
            "ok": true, "lcp": null, "cls": 0.0, "tbt": 0.0,
            "long_tasks": 0, "shifts": 0, "window_ms": 1000.0,
        });
        assert_eq!(parse(&no_lcp, "none").expect("仍应解析").lcp_ms, None);
    }

    #[test]
    fn json_round_trip_has_every_field() {
        let sample = PerfSample {
            lcp_ms: Some(1.0),
            cls: 0.1,
            tbt_ms: 2.0,
            long_tasks: 1,
            shifts: 1,
            window_ms: 1000,
            throttle: "none".to_string(),
        };
        let value = to_json(&sample);
        for key in [
            "lcp_ms",
            "cls",
            "tbt_ms",
            "long_tasks",
            "shifts",
            "window_ms",
            "throttle",
        ] {
            assert!(value.get(key).is_some(), "缺字段 {key}");
        }
    }
}
