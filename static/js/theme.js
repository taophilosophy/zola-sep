const root = document.documentElement;
const toggle = document.querySelector('[data-theme-toggle]');

const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
if (/Mac|iPhone|iPad|iPod/.test(platform)) {
  root.classList.add('sep-mac');
}

function storedTheme() {
  try {
    return localStorage.getItem('sep-theme');
  } catch (e) {
    return null;
  }
}

// persist=false 用于初始化与跟随系统：只有用户主动切换才写入 localStorage，
// 否则首次访问把系统偏好固化，之后系统换深浅色站点不再跟随。
function applyTheme(theme, persist) {
  root.dataset.theme = theme;
  // 代码块配色跟随 data-theme，而不是媒体查询：两张 giallo 表由首帧脚本
  // 通过 media 开关控制，这里复用同一函数，避免两处实现漂移。
  if (typeof window.sepSyncHighlight === 'function') {
    window.sepSyncHighlight(theme);
  }
  if (persist) {
    try {
      localStorage.setItem('sep-theme', theme);
    } catch (e) {
      /* 隐私模式忽略 */
    }
  }
  if (toggle) {
    // 文案由模板按当前语言注入，脚本只做状态切换，避免英文页出现中文 aria-label
    const label = theme === 'dark' ? toggle.dataset.labelLight : toggle.dataset.labelDark;
    if (label) {
      toggle.setAttribute('aria-label', label);
      toggle.setAttribute('title', label);
    }
  }
}

if (toggle) {
  toggle.addEventListener('click', () => {
    applyTheme(root.dataset.theme === 'dark' ? 'light' : 'dark', true);
  });
  applyTheme(root.dataset.theme === 'dark' ? 'dark' : 'light', false);
}

// 用户未主动选择时跟随操作系统。
const media = window.matchMedia('(prefers-color-scheme: dark)');
if (media.addEventListener) {
  media.addEventListener('change', (event) => {
    if (!storedTheme()) applyTheme(event.matches ? 'dark' : 'light', false);
  });
}

// 贴顶态从 <html> 转到顶栏、本地导航与目录按钮上：html 类会让每次切换都
// 重算整页样式（大页面实测单次 50–70 ms），局部类只重算这几个小子树。
const header = document.querySelector('.sep-header');
const localNav = document.querySelector('.sep-local-nav');
const catalogButtons = Array.from(document.querySelectorAll('.sep-catalog-btn'));
let atTop = null;
function applyTopState(value) {
  if (value === atTop) return;
  atTop = value;
  if (header) header.classList.toggle('sep-at-top', value);
  if (localNav) localNav.classList.toggle('sep-at-top', value);
  for (const button of catalogButtons) button.classList.toggle('sep-at-top', value);
}

// theme-init.js 把首帧类设在 <html> 上；同一任务内转成局部类再移除，避免闪烁。
applyTopState(root.classList.contains('sep-at-top'));
root.classList.remove('sep-at-top');

// 用顶部 8px 哨兵 + IntersectionObserver 代替逐帧 scroll 回调：滚动时不再有
// 任何 JS 执行，只有穿过贴顶阈值时才切换一次类（火焰图：旧实现对每个滚动帧
// 读 scrollY，移动端 4× 降速下每页 10–35 ms）。
const topSentinel = document.createElement('div');
topSentinel.className = 'sep-top-sentinel';
topSentinel.setAttribute('aria-hidden', 'true');
document.body.prepend(topSentinel);
if (typeof IntersectionObserver === 'function') {
  new IntersectionObserver(
    (entries) => {
      for (const entry of entries) applyTopState(entry.isIntersecting);
    },
    { threshold: 0 }
  ).observe(topSentinel);
} else {
  let ticking = false;
  const updateTopState = () => {
    applyTopState(window.scrollY < 8);
    ticking = false;
  };
  window.addEventListener(
    'scroll',
    () => {
      if (!ticking) {
        ticking = true;
        window.requestAnimationFrame(updateTopState);
      }
    },
    { passive: true }
  );
  updateTopState();
}

// Zola 的 Markdown 表格直接输出 <table>，宽表会把整页撑出横向滚动。
// 包一层可横向滚动的容器（保留 table 语义，不改 display），并让它可聚焦，
// 键盘用户也能滚动查看。无 JS 时退回整页横向滚动，内容仍可读。
for (const table of document.querySelectorAll('.sep-entry-body table')) {
  if (table.parentElement && table.parentElement.classList.contains('sep-table-wrap')) continue;
  const wrap = document.createElement('div');
  wrap.className = 'sep-table-wrap';
  wrap.tabIndex = 0;
  table.before(wrap);
  wrap.append(table);
}

// 渐进增强标记：CSS 与验收脚本据此判断脚本已生效
root.classList.add('sep-js');
