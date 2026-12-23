// 脚注气泡：把 Zola 的 GitHub 式脚注改写为 littlefoot 需要的 MultiMarkdown 结构，
// 再加载自托管的 littlefoot.js。脚本缺失时页面回退为文末脚注，不影响阅读。
const body = document.querySelector('.sep-entry-body');

if (body) {
  // References 列表的「返回原文」：锚点由 Zola 渲染脚注时生成，Markdown 源码里
  // 写死会被链接检查器判缺失；这里按 data-key 解析到首次引用（fr-<key>-1）。
  const backLabel = document.body.dataset.footnoteBack || '';
  Array.from(body.querySelectorAll('.sep-bib-backref[data-key]')).forEach((a) => {
    if (backLabel) a.setAttribute('aria-label', backLabel);
    const id = 'fr-' + a.dataset.key + '-1';
    if (document.getElementById(id)) {
      a.setAttribute('href', '#' + id);
    } else {
      a.remove();
    }
  });

  // Zola 0.23 的脚注链接是绝对 URL（…/#fn-…），不能再用 href^="#" 选择；
  // 统一从 URL 的 hash 取定义 id，站内站外都成立。
  const refs = Array.from(body.querySelectorAll('sup.footnote-reference > a[href]'));

  if (refs.length) {
    const container = document.createElement('div');
    container.className = 'footnotes';
    const list = document.createElement('ol');
    const seen = new Map();

    refs.forEach((link, index) => {
      const href = link.getAttribute('href') || '';
      const hash = new URL(href, window.location.href).hash;
      let label = hash.slice(1);
      try {
        label = decodeURIComponent(label);
      } catch (e) {
        /* 畸形 % 序列：按原样查定义，不中断其余脚注 */
      }
      if (!label || seen.has(label)) return;
      const n = index + 1;
      seen.set(label, n);

      const sup = link.parentElement;
      // 保留 Zola 原引用 id（fr-<key>-<n>）：References 列表的「返回原文」指向它。
      // 气泡回链若也指向该 id，会被 littlefoot 按引用 id 剥离；另插一个
      // fnref 锚点专供气泡回链，两者互不干扰。
      if (sup && sup.tagName === 'SUP') {
        if (!sup.id) sup.id = 'sepref:' + n;
        const anchor = document.createElement('span');
        anchor.id = 'fnref:' + n;
        anchor.className = 'sep-fnref-anchor';
        sup.after(anchor);
        sup.classList.add('footnote-ref');
      }
      link.setAttribute('href', '#fn:' + n);
      link.textContent = String(n);

      const def = document.getElementById(label);
      if (!def) return;

      const li = document.createElement('li');
      li.className = 'footnote';
      li.id = 'fn:' + n;
      def.querySelectorAll('.footnote-definition-label').forEach((el) => el.remove());
      // Zola 原生回链（↩）随定义一起搬过来会重复，先移除
      def.querySelectorAll('a[href*="#fr-"]').forEach((el) => el.remove());
      li.append(...Array.from(def.childNodes));
      def.remove();

      const back = document.createElement('a');
      back.href = '#fnref:' + n;
      back.className = 'footnote-backref';
      back.setAttribute('aria-label', document.body.dataset.footnoteBack || 'Back to reference');
      back.textContent = '↩';
      (li.querySelector('p:last-of-type') || li).append(back);

      list.append(li);
    });

    if (list.children.length) {
      container.append(list);
      // 定义已搬入新列表；Zola 原生的空脚注区一并清掉
      body.querySelectorAll('.footnotes').forEach((el) => el.remove());
      body.append(container);

      // littlefoot 地址由模板写入 meta（带 cachebust 指纹），避免主题更新后命中旧缓存。
      // 气泡脚本与初始化约 30–40 ms（移动端 4× 降速实测），首屏并不需要：延后到
      // 浏览器空闲时再加载；读者在脚注引用上悬停/聚焦/触摸时立即提前加载。
      let littlefootStarted = false;
      const startLittlefoot = () => {
        if (littlefootStarted) return;
        littlefootStarted = true;
        const lfMeta = document.querySelector('meta[name="sep-littlefoot"]');
        const baseMeta = document.querySelector('meta[name="sep-base"]');
        const base = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');
        const script = document.createElement('script');
        script.src = lfMeta && lfMeta.content ? lfMeta.content : new URL('js/littlefoot.js', base).href;
        script.addEventListener('load', () => {
          const lf = window.littlefoot;
          const init = lf && (lf.littlefoot || lf.default || lf);
          if (typeof init === 'function') {
            init({ activateOnHover: false, dismissOnUnhover: false });
          }
        });
        document.head.append(script);
      };
      const onFootnoteIntent = (event) => {
        if (event.target instanceof Element && event.target.closest('sup.footnote-reference')) {
          startLittlefoot();
        }
      };
      document.addEventListener('pointerover', onFootnoteIntent, { passive: true });
      document.addEventListener('focusin', onFootnoteIntent);
      document.addEventListener('touchstart', onFootnoteIntent, { passive: true });
      if (typeof window.requestIdleCallback === 'function') {
        window.requestIdleCallback(startLittlefoot, { timeout: 3000 });
      } else {
        window.setTimeout(startLittlefoot, 2000);
      }
    }
  }
}
