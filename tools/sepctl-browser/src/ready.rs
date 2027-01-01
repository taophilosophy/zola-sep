//! 就绪判定（ARCH §4.4）。**不许用 `sleep` 猜。**
//!
//! 三层叠加：L1 文档事件（Rust 侧等 `load`）、L2 网络空闲（Rust 侧轮询计数）、
//! L3 语义条件（本文件的 JS，一次 `evaluate` 跑完）。
//!
//! 为什么 L3 要写成"一次 async IIFE"而不是多次 evaluate：每次 `Runtime.evaluate`
//! 都要一次 round-trip，六七次往返在 372 次加载上就是几万次 IPC；而且分开写容易
//! 忘记"末帧两次 rAF"。合成一个 Promise 后，超时语义也只在一个地方。

use std::fmt::Write as _;

/// L1 文档事件的上限。
pub const L1_TIMEOUT_MS: u64 = 20_000;
/// L2 网络空闲窗口。
pub const L2_IDLE_MS: u64 = 500;
/// L2 上限。
pub const L2_TIMEOUT_MS: u64 = 10_000;
/// L3 单条上限。
pub const L3_TIMEOUT_MS: u64 = 8_000;

/// L3 的等待脚本。
///
/// 返回 `{ok, reason, fonts, mathjax, pagefind, frames}`：`reason` 说明哪一条没等到，
/// 便于报告里直接看出"是字体没就绪还是 `MathJax` 没起来"。
#[must_use]
pub fn wait_script() -> String {
    format!(
        r#"(async () => {{
  const withTimeout = (promise, ms, reason) =>
    Promise.race([promise, new Promise((resolve) => setTimeout(() => resolve({{ ok: false, reason }}), ms))]);
  const out = {{ ok: true, reason: "", fonts: "unknown", mathjax: "n/a", pagefind: "n/a", frames: 2 }};

  // readyState 必须 complete（L1 的补强：defer 脚本此时才跑完）
  // 等不到时**必须记录**：此时量 scrollWidth 只是中间态，会把「文档还没解析完」
  // 误判成「横向溢出」（2026-12-24 全量扫描实测：/en/s/science-big-data/ 在
  // readyState=interactive 被量出 71 px 溢出，三次定向复测 readyState=complete
  // 时均为 0）。故置 `docComplete=false`，由调用方跳过布局断言并登记跳过原因。
  out.docComplete = true;
  if (document.readyState !== "complete") {{
    const waited = await withTimeout(
      new Promise((resolve) => window.addEventListener("load", resolve, {{ once: true }})),
      {L3_TIMEOUT_MS}, "readyState"
    );
    if (waited && waited.ok === false) {{
      out.docComplete = false;
      out.reason = waited.reason;
    }}
  }}
  if (!out.docComplete) {{
    // 未完成解析：不量布局（中间态不可判），只回报就绪结论。
    out.ok = false;
    return out;
  }}

  // 字体：就绪或 500 ms 放过（font-display: optional 下可能永久 pending）
  if (document.fonts && document.fonts.status !== "loaded") {{
    await withTimeout(document.fonts.ready.then(() => true), 500, "fonts");
  }}
  out.fonts = document.fonts ? document.fonts.status : "unsupported";

  // MathJax：仅当页面真的有公式时才等它，17 MB 是超时误判的主要来源。
  // 主题 math.js 的 startup.typeset=false 会把 typesetPromise 推迟到启动后单独调用，
  // 只等 startup.promise 会在排版完成前测布局（表格单元格公式会让 scrollWidth 瞬态变大）；
  // 优先等主题暴露的 __sepMathReady（启动+排版+标签全部完成）。
  const mathReady = window.__sepMathReady
    || (window.MathJax && window.MathJax.startup && window.MathJax.startup.promise);
  if (document.querySelector(".sep-math") && mathReady) {{
    const started = await withTimeout(
      Promise.resolve(mathReady).then(() => true),
      {L3_TIMEOUT_MS}, "mathjax"
    );
    out.mathjax = started && started.ok === false ? started.reason : "ready";
  }} else if (document.querySelector(".sep-math")) {{
    out.mathjax = "svg-only";
  }}

  // Pagefind：wasm 懒加载，早读会 404
  if (document.querySelector("[data-search-open]") && window.pagefind) {{
    try {{
      await withTimeout(window.pagefind.options(), {L3_TIMEOUT_MS}, "pagefind");
      out.pagefind = "ready";
    }} catch (error) {{
      out.pagefind = "error: " + String(error);
    }}
  }} else if (document.querySelector("[data-search-open]")) {{
    out.pagefind = "pending";
  }}

  // 末帧：连续两次 rAF，保证布局稳定后再量 scrollWidth。
  // 后台标签页/被节流的 target 上 rAF 可能永不触发（并行扫描实测会卡到 4 分钟），
  // 因此加 250 ms 兜底：可见页仍等两帧，隐藏页最多多等 0.25 s 继续量测。
  await new Promise((resolve) => {{
    let settled = false;
    const finish = () => {{
      if (!settled) {{
        settled = true;
        resolve();
      }}
    }};
    requestAnimationFrame(() => requestAnimationFrame(finish));
    setTimeout(finish, 250);
  }});
  // 横向溢出度量必须在末帧之后取：字体换行、MathJax 撑宽都会改变 scrollWidth，
  // 早取会量到中间态。html 与 body 都取，理由见 layout.rs 的注释。
  const doc = document.documentElement;
  const body = document.body;
  out.layout = {{
    innerWidth: window.innerWidth,
    htmlScrollWidth: doc ? doc.scrollWidth : 0,
    bodyScrollWidth: body ? body.scrollWidth : 0,
    clientWidth: doc ? doc.clientWidth : 0
  }};
  out.ok = true;
  return out;
}})()"#
    )
}

/// 网络空闲判定（纯函数，便于单测）。
///
/// 输入是"在途请求数"的时间序列采样，输出是否观察到至少一个 ≥`idle_ms` 的空闲窗口。
#[must_use]
pub fn observed_idle_window(samples: &[(u64, i64)], idle_ms: u64) -> bool {
    let mut last_busy: Option<u64> = None;
    for (timestamp, outstanding) in samples {
        if *outstanding > 0 {
            last_busy = Some(*timestamp);
            continue;
        }
        if let Some(busy) = last_busy
            && timestamp.saturating_sub(busy) >= idle_ms
        {
            return true;
        }
    }
    // 全程无在途请求也算空闲。
    samples.iter().all(|(_, outstanding)| *outstanding == 0) && !samples.is_empty()
}

/// 「环境挂起」分类结果（写进报告的 `pages[].stall`）。
///
/// 为什么要单列：壳仓 quality 在 `/a/abduction/` 上出现过 12 次加载 6 次失败，
/// **打印出来的各项缺陷计数全为 0**，只有 15–19 条在途未响应请求与
/// `readyState: interactive`。这种失败与「页面真有缺陷」在报告里长得一样，
/// 排查方向一开始就会错。分类本身**不放宽判定**：带 `stall` 的加载照样按原有
/// 缺陷计数判定失败（见 `RunReport::load_failed`），只是把「环境挂起」标出来。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stall {
    /// 在途未响应请求数。
    pub pending: usize,
    /// 就绪判定结束时的 `document.readyState`。
    pub ready_state: Option<String>,
    /// 在途请求里属于渲染关键资源的条数（`css` / `script` / `font`）。
    pub blocking: usize,
    /// 下游缺陷计数之和（console/log/CSP/network/DOM/noJS/布局/主题/axe/异常/弹窗）。
    ///
    /// 文档没解析完时这些计数是**在中间态文档上量到的**：`theme-init.js` 可能还没跑、
    /// CSS 可能还没应用，于是「主题不符」和「axe 大量违规」都只是挂起的后果。
    /// 报告里带着这个数，读者能一眼看出「stall 之后还有 N 条下游计数」。
    pub defects: usize,
}

impl Stall {
    /// 序列化进报告。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "pending": self.pending,
            "ready_state": self.ready_state,
            "blocking": self.blocking,
            "defects": self.defects,
        })
    }

    /// 人类可读的一行（失败摘要用）。
    #[must_use]
    pub fn line(&self) -> String {
        let mut line = format!(
            "stall：{} 条在途未响应请求（渲染关键资源 {} 条），readyState={}",
            self.pending,
            self.blocking,
            self.ready_state.as_deref().unwrap_or("unknown")
        );
        if self.defects > 0 {
            let _ = write!(
                line,
                "；另有 {} 条下游计数（在未完成文档上测得，需复测确认）",
                self.defects
            );
        }
        line
    }
}

/// 在途未响应请求的分类（纯函数，便于单测）。
///
/// 判定为 `stall` 的两个条件（满足其一）：
///   1. `pending` 非空且 `defects == 0`——请求发出去了但永远没拿到响应头，
///      而其它一切干净：只可能是环境（服务器排队、浏览器网络服务被饿死等）；
///   2. `pending` 非空且文档**没有**到达 `readyState=complete`——这时下游断言
///      （主题、axe、DOM、布局）都是在中间态文档上量的，不能当站点证据。
///      壳仓 run 51584789380 的现场就属于这一类：6 次失败的打印计数全 0，
///      实际把加载判红的是「主题不符 + axe 违规」这两个下游后果。
///
/// 文档已完成解析、pending 仍非空且确实存在下游计数时**不**判 stall：
/// 那更可能是真缺陷（例如脚本持续轮询）拖住了网络，不能拿"环境问题"洗白。
#[must_use]
pub fn classify_stall(
    pending: &[String],
    ready_state: Option<&str>,
    defects: usize,
) -> Option<Stall> {
    if pending.is_empty() {
        return None;
    }
    let complete = ready_state == Some("complete");
    if defects > 0 && complete {
        return None;
    }
    let blocking = pending.iter().filter(|url| is_render_blocking(url)).count();
    Some(Stall {
        pending: pending.len(),
        ready_state: ready_state.map(ToString::to_string),
        blocking,
        defects,
    })
}

/// 是否是**渲染关键**资源（CSS / script / 字体）。
///
/// 判据只看路径扩展名：查询串（Zola 的 `?h=`）先剥掉。字体算关键资源是因为
/// 主题对中文正文用 `font-display: swap/optional`，字体没到时文本仍可读、但
/// `document.fonts.ready` 不落定；把它计入 `blocking` 是为了在报告里区分
/// 「卡在 CSS/脚本」与「只卡在字体尾部」两种挂起形态。
#[must_use]
pub fn is_render_blocking(url: &str) -> bool {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let lower = path.to_ascii_lowercase();
    [".css", ".js", ".mjs", ".woff2", ".woff", ".ttf", ".otf"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_embeds_the_three_semantic_waits() {
        let script = wait_script();
        for needle in [
            "document.fonts",
            "window.MathJax",
            "window.pagefind",
            ".sep-math",
            "requestAnimationFrame",
            "document.readyState",
            "docComplete",
        ] {
            assert!(script.contains(needle), "等待脚本缺 {needle}");
        }
        // 未完成解析必须提前返回、不量布局：早量 scrollWidth 会把中间态判成溢出。
        let doccomplete = script.find("docComplete").expect("缺 docComplete");
        let layout = script.find("htmlScrollWidth").expect("缺布局度量");
        assert!(doccomplete < layout, "docComplete 判定必须在布局量测之前");
        assert!(
            script.contains("if (!out.docComplete)"),
            "未完成解析必须走提前返回分支"
        );
        assert!(
            script.contains(&format!("{L3_TIMEOUT_MS}")),
            "必须带 L3 超时"
        );
        // 布局度量必须在末帧之后：顺序反了会量到字体换行前的中间态。
        let frames = script.find("requestAnimationFrame").expect("缺 rAF");
        assert!(frames < layout, "布局度量必须在两次 rAF 之后");
    }

    #[test]
    fn idle_window_needs_the_full_quiet_period() {
        // 忙碌到 1000，之后一直空闲到 1600 ⇒ 600 ms 空闲窗口
        let samples = vec![(0, 3), (500, 2), (1000, 1), (1100, 0), (1600, 0)];
        assert!(observed_idle_window(&samples, 500));
        // 只有 200 ms 的安静期，不够
        let samples = vec![(0, 3), (1000, 1), (1100, 0), (1300, 0)];
        assert!(!observed_idle_window(&samples, 500));
    }

    #[test]
    fn never_busy_counts_as_idle() {
        assert!(observed_idle_window(&[(0, 0), (100, 0)], 500));
        assert!(!observed_idle_window(&[], 500), "没有采样不算观察到空闲");
    }

    #[test]
    fn stall_requires_pending_and_zero_defects() {
        // 壳仓 quality run 51584789380 的现场：15–19 条在途、readyState=interactive。
        // 这正是「环境挂起」而不是站点缺陷。
        let pending = vec![
            "http://127.0.0.1:8899/css/components.css?h=9796".to_string(),
            "http://127.0.0.1:8899/fonts/lxgwwenkaigb/lxgwwenkaigb-subset-004.woff2".to_string(),
        ];
        let stall = classify_stall(&pending, Some("interactive"), 0).expect("应判为 stall");
        assert_eq!(stall.pending, 2);
        assert_eq!(stall.blocking, 2, "css 与字体都算渲染关键资源");
        assert_eq!(stall.ready_state.as_deref(), Some("interactive"));
        assert_eq!(stall.defects, 0);
        assert!(stall.line().contains("stall"), "{}", stall.line());

        // 没有在途请求就不是挂起（那是普通的加载失败）。
        assert!(classify_stall(&[], Some("complete"), 0).is_none());
        assert!(classify_stall(&[], Some("interactive"), 0).is_none());
    }

    #[test]
    fn incomplete_document_marks_stall_even_with_downstream_counts() {
        // 壳仓实际形态：打印出的缺陷计数全 0，但把加载判红的是「主题不符 + axe」，
        // 而这两项都是在 readyState=interactive 的中间态文档上测的。文档没解析完
        // 时它们不能当站点证据，必须标 stall 并带上缺陷计数。
        let pending = vec!["http://127.0.0.1:8899/css/layout.css".to_string()];
        let stall = classify_stall(&pending, Some("interactive"), 188).expect("应判为 stall");
        assert_eq!(stall.defects, 188);
        assert!(stall.line().contains("下游计数"), "{}", stall.line());

        // 文档已完成解析、却还有在途请求并且真有缺陷 ⇒ 不判 stall（可能是站点缺陷）。
        assert!(classify_stall(&pending, Some("complete"), 2).is_none());
        // 文档已完成解析、在途请求是孤零零的字体、其它干净 ⇒ 仍是 stall（环境）。
        assert!(classify_stall(&pending, Some("complete"), 0).is_some());
        // readyState 未知（`--no-js` 或取状态失败）但其它干净 ⇒ 按 stall 处理。
        assert!(classify_stall(&pending, None, 0).is_some());
    }

    #[test]
    fn stall_counts_only_render_blocking_resources() {
        let pending = vec![
            "http://127.0.0.1:8899/css/layout.css".to_string(),
            "http://127.0.0.1:8899/js/theme-init.js".to_string(),
            "http://127.0.0.1:8899/img/hero.png".to_string(),
            "http://127.0.0.1:8899/data.json".to_string(),
        ];
        let stall = classify_stall(&pending, Some("loading"), 0).expect("应判为 stall");
        assert_eq!(stall.blocking, 2, "只有 css/js 算渲染关键资源");
        assert!(is_render_blocking("http://x/a.woff2?h=1"));
        assert!(!is_render_blocking("http://x/a.png"));
        assert!(!is_render_blocking("http://x/a.json"));
    }
    #[test]
    fn stall_json_shape() {
        let stall = Stall {
            pending: 3,
            ready_state: Some("interactive".to_string()),
            blocking: 1,
            defects: 2,
        };
        let json = stall.to_json();
        assert_eq!(json["pending"], serde_json::json!(3));
        assert_eq!(json["ready_state"], serde_json::json!("interactive"));
        assert_eq!(json["blocking"], serde_json::json!(1));
        assert_eq!(json["defects"], serde_json::json!(2));
    }
}
