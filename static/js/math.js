const body = document.querySelector('.sep-entry-body');
if (body) {
  const text = body.textContent || '';
  const hasMath = body.querySelector('.math-tex, .math-display') || /\$[^$\n]+\$/.test(text);
  if (hasMath && !window.MathJax) {
    const cfgMeta = document.querySelector('meta[name="sep-mathjax"]');
    const baseMeta = document.querySelector('meta[name="sep-base"]');
    const siteBase = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');
    const src = cfgMeta && cfgMeta.content ? cfgMeta.content : new URL('mathjax/tex-svg.js', siteBase).href;

    window.MathJax = {
      tex: {
        inlineMath: [['$', '$'], ['\\(', '\\)']],
        displayMath: [['$$', '$$'], ['\\[', '\\]']]
      },
      svg: { fontCache: 'global' },
      startup: { typeset: false }
    };

    const script = document.createElement('script');
    script.src = src;
    script.async = true;
    script.addEventListener('load', () => {
      const startup = window.MathJax && window.MathJax.startup;
      if (startup && startup.promise) {
        startup.promise.then(() => window.MathJax.typesetPromise()).catch(() => {});
      }
    });
    document.head.append(script);
  }
}
