// Google Analytics 4 加载器：模板只输出 meta[name="sep-analytics"] 与本文件，
// 不再输出内联 script，因此 CSP 的 script-src 不需要 'unsafe-inline' 或内联哈希。
// 是否加载、是否尊重 DNT/GPC、是否发送 page_view 都由 meta 的 data-* 决定。
const meta = document.querySelector('meta[name="sep-analytics"]');

if (meta) {
  const id = meta.content;
  if (/^G-[A-Z0-9]+$/.test(id)) {
    const respectDnt = meta.dataset.respectDnt === 'true';
    const sendPageView = meta.dataset.sendPageView !== 'false';
    const dnt = respectDnt && (
      navigator.doNotTrack === '1' || navigator.doNotTrack === 'yes' ||
      window.doNotTrack === '1' || window.doNotTrack === 'yes' ||
      navigator.globalPrivacyControl === true
    );

    if (!dnt) {
      const preconnect = document.createElement('link');
      preconnect.rel = 'preconnect';
      preconnect.href = 'https://www.googletagmanager.com';
      document.head.appendChild(preconnect);

      const script = document.createElement('script');
      script.async = true;
      script.src = 'https://www.googletagmanager.com/gtag/js?id=' + encodeURIComponent(id);
      document.head.appendChild(script);

      window.dataLayer = window.dataLayer || [];
      function gtag() { window.dataLayer.push(arguments); }
      window.gtag = gtag;
      gtag('js', new Date());
      if (sendPageView) gtag('config', id);
      else gtag('config', id, { send_page_view: false });
    }
  }
}
