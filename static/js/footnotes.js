// 脚注气泡：把 Zola 的 GitHub 式脚注改写为 littlefoot 需要的 MultiMarkdown 结构，
// 再加载自托管的 littlefoot.js。脚本缺失时页面回退为文末脚注，不影响阅读。
const body = document.querySelector('.sep-entry-body');

if (body) {
  const refs = Array.from(body.querySelectorAll('sup.footnote-reference > a[href^="#"]'));

  if (refs.length) {
    const container = document.createElement('div');
    container.className = 'footnotes';
    const list = document.createElement('ol');
    const seen = new Map();

    refs.forEach((link, index) => {
      const label = decodeURIComponent((link.getAttribute('href') || '').slice(1));
      if (!label || seen.has(label)) return;
      const n = index + 1;
      seen.set(label, n);

      const sup = link.parentElement;
      if (sup && sup.tagName === 'SUP') {
        sup.id = 'fnref:' + n;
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
      li.append(...Array.from(def.childNodes));
      def.remove();

      const back = document.createElement('a');
      back.href = '#fnref:' + n;
      back.className = 'footnote-backref';
      back.setAttribute('aria-label', '返回正文');
      back.textContent = '↩';
      (li.querySelector('p:last-of-type') || li).append(back);

      list.append(li);
    });

    if (list.children.length) {
      container.append(list);
      body.append(container);

      const meta = document.querySelector('meta[name="sep-base"]');
      const base = (meta && meta.content ? meta.content : '/').replace(/\/?$/, '/');
      const script = document.createElement('script');
      script.src = new URL('js/littlefoot.js', base).href;
      script.addEventListener('load', () => {
        const lf = window.littlefoot;
        const init = lf && (lf.littlefoot || lf.default || lf);
        if (typeof init === 'function') {
          init({ activateOnHover: false, dismissOnUnhover: false });
        }
      });
      document.head.append(script);
    }
  }
}
