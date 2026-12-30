// 脚注气泡：把 Zola 的脚注改写为 littlefoot 需要的 MultiMarkdown 结构（#fn:N 与
// 一一对应的 <li id="fn:N">），再按需加载自托管的 littlefoot.js。
// 同一脚注被引用多次时，每次引用各得一条编号连续的条目（1, 2, 3...），
// 所有引用链接与回链的 hash 都指向 DOM 中实际存在的 id；脚本未加载或禁用 JS
// 时页面回退为文末脚注列表，跳转与回跳同样可用。

const body = document.querySelector('.sep-entry-body');
const pageLang = ((document.documentElement && document.documentElement.getAttribute('lang')) || 'en').toLowerCase();
const isZhPage = pageLang.indexOf('zh') === 0;
const backLabel = document.body.dataset.footnoteBack || (isZhPage ? '返回引用' : 'Back to reference');

const hashIdOf = (href) => {
  if (!href) return '';
  let hash = '';
  try {
    hash = new URL(href, window.location.href).hash;
  } catch (e) {
    const idx = href.indexOf('#');
    hash = idx >= 0 ? href.slice(idx) : '';
  }
  let label = hash.slice(1);
  try {
    label = decodeURIComponent(label);
  } catch (e) {
    /* 畸形 % 序列：按原样查定义，不中断其余脚注 */
  }
  return label;
};

if (body) {
  // 先把正文中已有的脚注定义按原 id 建索引，后面插入的别名锚点不会干扰查找。
  const refs = Array.from(body.querySelectorAll('sup.footnote-reference > a[href]'));
  const defsByLabel = new Map();
  refs.forEach((link) => {
    const label = hashIdOf(link.getAttribute('href'));
    if (label && !defsByLabel.has(label)) {
      defsByLabel.set(label, document.getElementById(label));
    }
  });

  if (refs.length) {
    const container = document.createElement('div');
    container.className = 'footnotes sep-footnotes';
    const list = document.createElement('ol');
    const usedDefs = new Set();
    const cleanedTemplates = new Map();
    const seqNums = new Set();
    let seq = 0;

    // 深度清理后的定义模板：去掉原编号 <sup> 与 Zola 原生回链（↩/↩2...），
    // 原生回链在 <a href="...#fr-..."> 上，按 href 中的 #fr- 或 #sepref: 匹配。
    const cleanedTemplateFor = (label, def) => {
      if (cleanedTemplates.has(label)) return cleanedTemplates.get(label);
      const tpl = def.cloneNode(true);
      tpl.querySelectorAll('.footnote-definition-label').forEach((el) => el.remove());
      tpl.querySelectorAll('a[href]').forEach((a) => {
        const h = a.getAttribute('href') || '';
        if (h.indexOf('#fr-') >= 0 || h.indexOf('#sepref:') >= 0 || a.classList.contains('footnote-backref')) {
          a.remove();
        }
      });
      cleanedTemplates.set(label, tpl);
      return tpl;
    };

    refs.forEach((link) => {
      const label = hashIdOf(link.getAttribute('href'));
      const def = label ? defsByLabel.get(label) : null;
      // 找不到正文内定义的引用不改写 href，保留浏览器原生解析结果。
      if (!label || !def) return;

      seq += 1;
      const n = seq;
      seqNums.add(n);

      const sup = link.parentElement;
      if (sup && sup.tagName === 'SUP') {
        if (!sup.id) sup.id = 'sepref:' + n;
        const anchor = document.createElement('span');
        anchor.id = 'fnref:' + n;
        anchor.className = 'sep-fnref-anchor';
        sup.after(anchor);
        sup.classList.add('footnote-ref');
      }
      link.setAttribute('href', '#fn:' + n);
      const prevText = (link.textContent || '').trim();
      link.textContent = prevText.indexOf('[') === 0 ? '[' + n + ']' : String(n);

      const tpl = cleanedTemplateFor(label, def);
      const li = document.createElement('li');
      li.className = 'footnote';
      li.id = 'fn:' + n;
      li.append(...Array.from(tpl.childNodes).map((node) => node.cloneNode(true)));

      // 首个条目内保留原定义 id（如 fn-a）作为不换行别名锚点，
      // 站外分享的 #fn-a 旧链接与 builder 输出 href="#fn-a" 都仍能落到该条目。
      if (!usedDefs.has(label)) {
        usedDefs.add(label);
        const existing = document.getElementById(label);
        if (!existing || existing === def) {
          const alias = document.createElement('span');
          alias.id = label;
          li.prepend(alias);
        }
      }

      const back = document.createElement('a');
      back.setAttribute('href', '#fnref:' + n);
      back.className = 'footnote-backref';
      back.setAttribute('aria-label', backLabel);
      back.textContent = '↩';
      const ps = li.querySelectorAll('p');
      (ps.length ? ps[ps.length - 1] : li).append(' ', back);
      list.append(li);
    });

    if (list.children.length) {
      // 先移除已消费的原生定义，再清掉变空的 Zola <section class="footnotes"> 包装。
      usedDefs.forEach((label) => {
        const def = defsByLabel.get(label);
        if (!def || !def.parentNode) return;
        const sectionBox = def.closest('.footnotes');
        const parent = def.parentElement;
        def.remove();
        if (sectionBox && sectionBox !== container) {
          if (!sectionBox.querySelector('li') && !sectionBox.querySelector('.footnote-definition')) {
            sectionBox.remove();
          }
        } else if (parent && parent.tagName === 'OL' && !parent.querySelector('li')) {
          const outer = parent.parentElement;
          parent.remove();
          if (outer && outer !== body && !outer.children.length && outer.tagName !== 'DIV') outer.remove();
        }
      });
      container.append(list);
      body.append(container);

      // littlefoot 地址与完整性哈希由模板写入 meta（带 cachebust 指纹），避免旧缓存与 SRI 缺失。
      const lfMeta = document.querySelector('meta[name="sep-littlefoot"]');
      const sriMeta = document.querySelector('meta[name="sep-littlefoot-integrity"]');
      const baseMeta = document.querySelector('meta[name="sep-base"]');
      const base = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');
      let littlefootLoading = false;
      let littlefootLoaded = false;
      let littlefootInitialized = false;
      let littlefootWanted = false;
      let littlefootApi = null;
      let pendingFootnote = null;
      const runLittlefoot = () => {
        if (littlefootInitialized || !littlefootLoaded || !littlefootWanted) return;
        const lf = window.littlefoot;
        const init = lf && (lf.littlefoot || lf.default || lf);
        if (typeof init === 'function') {
          littlefootInitialized = true;
          const footnoteWord = isZhPage ? '脚注' : 'Footnote';
          const seeFootnote = isZhPage ? '查看脚注' : 'See Footnote';
          littlefootApi = init({
            activateOnHover: false,
            dismissOnUnhover: false,
            buttonTemplate:
              '<button class="littlefoot__button" id="<% reference %>" title="' + seeFootnote + ' <%= number %>">' +
              '<svg role="img" aria-labelledby="title-<% reference %>" viewbox="0 0 31 6" preserveAspectRatio="xMidYMid">' +
              '<title id="title-<% reference %>">' + footnoteWord + ' <%= number %></title>' +
              '<circle r="3" cx="3" cy="3" fill="white"></circle><circle r="3" cx="15" cy="3" fill="white"></circle><circle r="3" cx="27" cy="3" fill="white"></circle>' +
              '</svg></button>',
          });
          if (pendingFootnote && littlefootApi && typeof littlefootApi.activate === 'function') {
            littlefootApi.activate(pendingFootnote);
          }
          pendingFootnote = null;
        }
      };
      const loadLittlefoot = () => {
        if (littlefootLoading) return;
        littlefootLoading = true;
        const script = document.createElement('script');
        script.src = lfMeta && lfMeta.content ? lfMeta.content : new URL('js/littlefoot.js', base).href;
        if (sriMeta && sriMeta.content) script.integrity = sriMeta.content;
        script.addEventListener('load', () => {
          littlefootLoaded = true;
          runLittlefoot();
        });
        document.head.append(script);
      };
      const startLittlefoot = (footnoteId) => {
        littlefootWanted = true;
        if (footnoteId) pendingFootnote = footnoteId;
        if (littlefootLoaded) {
          runLittlefoot();
          if (
            littlefootInitialized &&
            pendingFootnote &&
            littlefootApi &&
            typeof littlefootApi.activate === 'function'
          ) {
            littlefootApi.activate(pendingFootnote);
            pendingFootnote = null;
          }
        } else {
          loadLittlefoot();
        }
      };
      const footnoteIdOf = (link) => {
        const match = /^#fn:(\d+)$/.exec(link.getAttribute('href') || '');
        return match ? match[1] : null;
      };
      const onFootnoteIntent = (event) => {
        if (event.pointerType && event.pointerType !== 'mouse') return;
        if (event.target instanceof Element && event.target.closest('sup.footnote-reference')) {
          startLittlefoot(null);
        }
      };
      const onFootnoteTouchStart = (event) => {
        const link =
          event.target instanceof Element
            ? event.target.closest('sup.footnote-reference a[href^="#fn:"]')
            : null;
        if (!link) return;
        if (littlefootLoaded) {
          event.preventDefault();
          startLittlefoot(footnoteIdOf(link));
        } else {
          startLittlefoot(null);
        }
      };
      document.addEventListener('pointerover', onFootnoteIntent, { passive: true });
      document.addEventListener('focusin', onFootnoteIntent);
      document.addEventListener('touchstart', onFootnoteTouchStart, { passive: false });
      if (typeof window.requestIdleCallback === 'function') {
        window.requestIdleCallback(loadLittlefoot, { timeout: 3000 });
      } else {
        window.setTimeout(loadLittlefoot, 2000);
      }
    }
  }

  // References 列表的「返回原文」：优先保留 builder 已给出的有效 href（如 #fn-<key>），
  // 否则回落到首次引用 fr-<key>-1；都不存在时保留原链接不删除。
  Array.from(body.querySelectorAll('.sep-bib-backref[data-key]')).forEach((a) => {
    if (backLabel) a.setAttribute('aria-label', backLabel);
    const curHref = a.getAttribute('href') || '';
    const curId = hashIdOf(curHref);
    if (curId && document.getElementById(curId)) return;
    const firstRef = document.getElementById('fr-' + a.dataset.key + '-1');
    if (firstRef) {
      a.setAttribute('href', '#fr-' + a.dataset.key + '-1');
    }
  });
}
