//! `--no-js` 的静态可读性断言（T13）。
//!
//! 这条通路存在的理由：本主题的 CJK 字体是**动态加载**的，一旦 JS 全挂，用户至少还得
//! 能读到正文、目录、脚注与代码。所以 `--no-js` 不是"顺便测一下"，而是那条设计的兜底证明。
//!
//! 判定放在 Rust 里而不是页面脚本里：`Emulation.setScriptExecutionDisabled(true)` 之后
//! `Runtime.evaluate` **既不返回也不报错**（实测会永久挂起——不是超时，是永远没有响应），
//! 想在页面里跑断言是自相矛盾的。HTML 只能通过 `DOM.getOuterHTML` 取（DOM 域不受
//! 脚本开关影响），再在这里用 scraper 判。**下一个人改这条通路前先记住这一行。**
//!
//! 搜索入口**不纳入断言**：搜索依赖 Pagefind 的 wasm 与脚本，JS 关掉后不可用是已知取舍。
//! 把它写成"允许失败的例外"等于给 allowlist 增加一条永久噪声，不如不测。

use scraper::{Html, Selector};

/// 一条 `--no-js` 失败。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NoJsFailure {
    /// 规则名。
    pub rule: String,
    /// 人读说明。
    pub detail: String,
}

/// 正文文本的最小长度（去空白后）。
///
/// 40 个字节能滤掉"只有标题、只剩导航"的空壳，又不至于把 404 那种短页误伤
/// （404 走 base-bare，本函数对它只判 main 存在）。
const MIN_MAIN_TEXT: usize = 40;

/// 侧栏链接数的下限：有侧栏就必须至少有一个可点链接。小卷目录只有两个条目是正常的
/// （如只有 ref-one / ref-two 两页的演示卷），不能拿"三个"去误杀。
const MIN_SIDEBAR_LINKS: usize = 1;

/// 跑六条断言。
#[must_use]
pub fn assertions(html: &str) -> Vec<NoJsFailure> {
    let document = Html::parse_document(html);
    let mut failures: Vec<NoJsFailure> = Vec::new();

    let body_classes = attr_of(&document, "body", "class");
    let is_home = body_classes
        .split_whitespace()
        .any(|name| name == "is-home");
    let is_404 = body_classes
        .split_whitespace()
        .any(|name| name == "sep-404")
        || document.select(&sel("main.sep-404")).next().is_some();
    let has_sidebar = body_classes
        .split_whitespace()
        .any(|name| name == "has-sidebar");
    let has_aside = body_classes
        .split_whitespace()
        .any(|name| name == "has-aside");
    // 带显式 id 的 2–6 级标题是"该有页内大纲"的判据（与模板的 has_outline 同源：只有
    // 正文标题进 Zola 的 toc_source；section.html 自生成的 h2（条目/子卷）没有 id，不产生 TOC）。
    let has_outline_heads = document
        .select(&sel("h2[id], h3[id], h4[id], h5[id], h6[id]"))
        .next()
        .is_some();
    // 正文页 = page.html 的 article.sep-entry；分区页（section.html）带 sep-section 类，
    // 按设计不引入面包屑。
    let is_page = document.select(&sel("article.sep-entry")).next().is_some()
        && document
            .select(&sel("article.sep-section"))
            .next()
            .is_none();

    // ① 正文段落文本非空：main 里至少一个 <p> 有实质文字，且整体文本够长。
    let main_text: String = document
        .select(&sel("main"))
        .map(|element| element.text().collect::<String>())
        .collect();
    let text_len = main_text
        .split_whitespace()
        .collect::<String>()
        .chars()
        .count();
    // 首页与 404 不判正文：首页正文是子页卡片列表（可以没有 <p>），404 本来就极短。
    // 这两类页面在 --no-js 下的可读性由"侧栏/面包屑/标题"覆盖。
    if !is_404 && !is_home {
        let paragraphs = document
            .select(&sel("main p"))
            .filter(|element| {
                element
                    .text()
                    .collect::<String>()
                    .split_whitespace()
                    .collect::<String>()
                    .len()
                    >= 10
            })
            .count();
        if paragraphs == 0 {
            failures.push(NoJsFailure {
                rule: "nojs/main_paragraphs".to_string(),
                detail: "main 里没有含实质文字的 <p>（正文可能是 JS 注入的）".to_string(),
            });
        }
        if text_len < MIN_MAIN_TEXT {
            failures.push(NoJsFailure {
                rule: "nojs/main_text".to_string(),
                detail: format!("main 文本只有 {text_len} 字，少于 {MIN_MAIN_TEXT}"),
            });
        }
    }

    // ② 侧栏链接数：只对"该有侧栏"的页面判（首页按设计没有侧栏）。
    if has_sidebar {
        let links = document.select(&sel(".sep-sidebar a")).count();
        if links < MIN_SIDEBAR_LINKS {
            failures.push(NoJsFailure {
                rule: "nojs/sidebar_links".to_string(),
                detail: format!("侧栏只有 {links} 个链接，少于 {MIN_SIDEBAR_LINKS}"),
            });
        }
    }

    // ③ 脚注文本：仅当页面真的引用了脚注时才要求。
    let has_footnote_ref = document.select(&sel("sup a[href^='#']")).next().is_some()
        || document
            .select(&sel("a[data-footnote-ref]"))
            .next()
            .is_some();
    if has_footnote_ref {
        let text: String = document
            .select(&sel(
                ".sep-footnotes, section.footnotes, [role='doc-endnotes']",
            ))
            .map(|element| element.text().collect::<String>())
            .collect();
        if text.trim().is_empty() {
            failures.push(NoJsFailure {
                rule: "nojs/footnotes".to_string(),
                detail: "页面有脚注引用，但脚注区没有文本".to_string(),
            });
        }
    }

    // ④ 代码块文本：有 <pre> 就必须有文字。
    for element in document.select(&sel("pre")) {
        if element.text().collect::<String>().trim().is_empty() {
            failures.push(NoJsFailure {
                rule: "nojs/code_block".to_string(),
                detail: "存在空的 <pre>（代码块内容可能是 JS 注入的）".to_string(),
            });
            break;
        }
    }

    // ⑤ 本页 TOC 静态可读：该有右栏且正文有带 id 标题（2–6 级）的页面，TOC 里必须有锚点。
    if has_aside && has_outline_heads {
        let anchors = document.select(&sel(".sep-toc a")).count();
        if anchors == 0 {
            failures.push(NoJsFailure {
                rule: "nojs/toc".to_string(),
                detail: "右栏 TOC 里没有任何锚点".to_string(),
            });
        }
    }

    // ⑥ 面包屑：正文页必须有（分区页、首页与 404 按设计没有）。
    if is_page && document.select(&sel(".sep-breadcrumbs")).next().is_none() {
        failures.push(NoJsFailure {
            rule: "nojs/breadcrumbs".to_string(),
            detail: "正文页缺少面包屑".to_string(),
        });
    }

    failures.sort();
    failures
}

/// 取某标签第一个元素的属性。
fn attr_of(document: &Html, selector: &str, attribute: &str) -> String {
    document
        .select(&sel(selector))
        .next()
        .and_then(|element| element.value().attr(attribute))
        .unwrap_or_default()
        .to_string()
}

/// 编译选择器（这些是常量，写错会在单测里立刻炸）。
fn sel(text: &str) -> Selector {
    Selector::parse(text).expect("内置选择器必须合法")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 一个"静态可读"的正文页骨架：有侧栏/右栏/面包屑/脚注/代码块。
    const GOOD: &str = r##"<html><body class="sep-body has-sidebar has-aside">
<nav class="sep-breadcrumbs" aria-label="面包屑"><ol><li>首页</li></ol></nav>
<aside class="sep-sidebar"><a href="/a">a</a><a href="/b">b</a><a href="/c">c</a></aside>
<main>
  <article class="sep-entry">
  <h1>标题</h1>
  <h2 id="sec">小节</h2>
  <p>This is a sufficiently long paragraph that proves static readability without scripts.</p>
  <p>The second paragraph is also long enough to keep the total text length above the threshold.</p>
  <pre><code>let x = 1;</code></pre>
  <p>A footnote reference appears here<sup><a href="#fn1">1</a></sup>.</p>
  </article>
</main>
<aside class="sep-toc"><ul><li><a href="#sec">小节</a></li></ul></aside>
<section class="sep-footnotes"><ol><li id="fn1">脚注内容</li></ol></section>
</body></html>"##;

    #[test]
    fn static_page_passes_all_six() {
        let failures = assertions(GOOD);
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn js_injected_body_is_caught() {
        // 正文由脚本填充：关掉 JS 后 main 里只剩标题。
        let html = r##"<html><body class="sep-body has-sidebar has-aside">
<nav class="sep-breadcrumbs" aria-label="面包屑"><ol><li>首页</li></ol></nav>
<aside class="sep-sidebar"><a href="/a">a</a><a href="/b">b</a><a href="/c">c</a></aside>
<main><h1>标题</h1><div id="slot"></div></main>
<aside class="sep-toc"><ul><li><a href="#a">A</a></li></ul></aside>
<script>document.getElementById('slot').innerHTML = '<p>只有开 JS 才存在的正文段落文字。</p>';</script>
</body></html>"##;
        let failures = assertions(html);
        let rules: Vec<&str> = failures
            .iter()
            .map(|failure| failure.rule.as_str())
            .collect();
        assert!(rules.contains(&"nojs/main_paragraphs"), "{rules:?}");
        assert!(rules.contains(&"nojs/main_text"), "{rules:?}");
    }

    #[test]
    fn sidebar_toc_breadcrumbs_are_each_checked() {
        let mut html = GOOD.replace("has-sidebar", "");
        html = html.replace("has-aside", "");
        html = html.replace(
            r#"<nav class="sep-breadcrumbs" aria-label="面包屑"><ol><li>首页</li></ol></nav>"#,
            "",
        );
        let failures = assertions(&html);
        let rules: Vec<&str> = failures
            .iter()
            .map(|failure| failure.rule.as_str())
            .collect();
        assert!(rules.contains(&"nojs/breadcrumbs"), "{rules:?}");
        // 去掉 has-sidebar/has-aside 后这两条不再要求，属设计：
        // 首页与 404 本来就没有侧栏/右栏。
        assert!(!rules.contains(&"nojs/sidebar_links"), "{rules:?}");
        assert!(!rules.contains(&"nojs/toc"), "{rules:?}");
    }

    #[test]
    fn empty_code_block_is_caught() {
        let html = GOOD.replace("<pre><code>let x = 1;</code></pre>", "<pre></pre>");
        let failures = assertions(&html);
        assert!(
            failures
                .iter()
                .any(|failure| failure.rule == "nojs/code_block")
        );
    }

    #[test]
    fn missing_footnote_text_is_caught() {
        let html = GOOD.replace(
            "<section class=\"sep-footnotes\"><ol><li id=\"fn1\">脚注内容</li></ol></section>",
            "",
        );
        let failures = assertions(&html);
        assert!(
            failures
                .iter()
                .any(|failure| failure.rule == "nojs/footnotes")
        );
    }

    #[test]
    fn index_and_404_are_exempt() {
        let home =
            r#"<html><body class="sep-body is-home"><main><h1>首页</h1></main></body></html>"#;
        assert!(assertions(home).is_empty(), "{:?}", assertions(home));
        let not_found = r#"<html><body class="sep-body sep-404"><main class="sep-main sep-404"><p>404</p></main></body></html>"#;
        assert!(
            assertions(not_found).is_empty(),
            "{:?}",
            assertions(not_found)
        );
    }

    #[test]
    fn section_without_breadcrumbs_or_toc_passes() {
        // 分区页（article.sep-entry.sep-section）按设计没有面包屑；它的 h2 是模板自生成的
        // 分组标题（无 id），不产生 TOC。三条旧规则曾在这种页上误报。
        let section = r##"<html><body class="sep-body has-sidebar has-aside">
<aside class="sep-sidebar"><a href="/a">a</a><a href="/b">b</a></aside>
<main><article class="sep-entry sep-section">
<h1>分区</h1>
<h2>条目</h2>
<p>This is the section card list text, long enough to satisfy the static readability thresholds.</p>
</article></main>
</body></html>"##;
        let out = assertions(section);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn page_with_outline_heads_without_toc_is_caught() {
        let html = GOOD.replace(
            r##"<aside class="sep-toc"><ul><li><a href="#sec">小节</a></li></ul></aside>"##,
            "",
        );
        let out = assertions(&html);
        assert!(
            out.iter().any(|failure| failure.rule == "nojs/toc"),
            "{out:?}"
        );
    }
}
