const body = document.querySelector('.sep-entry-body');
if (body) {
  const text = body.textContent || '';
  // 构建器把识别出的公式统一包成 span.sep-math，运行期只认这个类名；
  // $...$ 保留给独立使用主题、没有构建器标记的站点作兜底。
  // 不要用正则认 \( / \[：Markdown 链接文字里的转义方括号会被误判成公式。
  const hasMath = body.querySelector('.sep-math') || /\$[^$\n]+\$/.test(text);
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
      // 显式钉住 TeX 宏的安全档：\href/\class/\style 只接受安全值，
      // 不依赖 MathJax 升级后的默认值（公式来自内容层）。
      options: { safe: { href: 'safe', class: 'safe', style: 'safe' } },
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
