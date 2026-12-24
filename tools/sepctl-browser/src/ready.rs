//! 就绪判定（ARCH §4.4）。**不许用 `sleep` 猜。**
//!
//! 三层叠加：L1 文档事件（Rust 侧等 `load`）、L2 网络空闲（Rust 侧轮询计数）、
//! L3 语义条件（本文件的 JS，一次 `evaluate` 跑完）。
//!
//! 为什么 L3 要写成"一次 async IIFE"而不是多次 evaluate：每次 `Runtime.evaluate`
//! 都要一次 round-trip，六七次往返在 372 次加载上就是几万次 IPC；而且分开写容易
//! 忘记"末帧两次 rAF"。合成一个 Promise 后，超时语义也只在一个地方。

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
/// 便于报告里直接看出"是字体没就绪还是 MathJax 没起来"。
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
      {l3}, "readyState"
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
      {l3}, "mathjax"
    );
    out.mathjax = started && started.ok === false ? started.reason : "ready";
  }} else if (document.querySelector(".sep-math")) {{
    out.mathjax = "svg-only";
  }}

  // Pagefind：wasm 懒加载，早读会 404
  if (document.querySelector("[data-search-open]") && window.pagefind) {{
    try {{
      await withTimeout(window.pagefind.options(), {l3}, "pagefind");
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
}})()"#,
        l3 = L3_TIMEOUT_MS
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
        if let Some(busy) = last_busy {
            if timestamp.saturating_sub(busy) >= idle_ms {
                return true;
            }
        }
    }
    // 全程无在途请求也算空闲。
    samples.iter().all(|(_, outstanding)| *outstanding == 0) && !samples.is_empty()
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
}
