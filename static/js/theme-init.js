// 首帧主题初始化：在样式表与正文之前运行，避免深浅色闪烁。
// 独立文件而非内联脚本，CSP 可直接用 script-src 'self'，无需维护内联哈希。
(function () {
  try {
    var query = new URLSearchParams(window.location.search).get('theme');
    var saved = query === 'light' || query === 'dark' ? query : localStorage.getItem('sep-theme');
    var dark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
    document.documentElement.dataset.theme = saved || (dark ? 'dark' : 'light');
    document.documentElement.classList.toggle('sep-at-top', window.scrollY < 8);
  } catch (e) {
    document.documentElement.dataset.theme = 'light';
  }
})();
