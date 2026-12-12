// 首帧主题初始化：在样式表与正文之前运行，避免深浅色闪烁。
// 独立文件而非内联脚本，CSP 可直接用 script-src 'self'，无需维护内联哈希。
(function () {
  // 代码高亮的两张表由 media 查询初始选中，而站点主题由 data-theme 决定；
  // 两者不是一回事：系统浅色 + 用户手动选深色时，media 仍会选中浅色那张。
  // 这里在首帧把不匹配的那张关掉，避免代码块配色与页面主题打架。
  function syncHighlight(theme) {
    var links = document.querySelectorAll('link[data-sep-giallo]');
    for (var i = 0; i < links.length; i += 1) {
      var on = links[i].getAttribute('data-sep-giallo') === theme;
      links[i].setAttribute('media', on ? 'all' : 'not all');
    }
  }
  try {
    var query = new URLSearchParams(window.location.search).get('theme');
    var saved = query === 'light' || query === 'dark' ? query : localStorage.getItem('sep-theme');
    var dark = window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches;
    var theme = saved || (dark ? 'dark' : 'light');
    document.documentElement.dataset.theme = theme;
    document.documentElement.classList.toggle('sep-at-top', window.scrollY < 8);
    syncHighlight(theme);
    // 切换按钮复用同一套逻辑，避免两处实现漂移。
    window.sepSyncHighlight = syncHighlight;
  } catch (e) {
    document.documentElement.dataset.theme = 'light';
    syncHighlight('light');
  }
})();
