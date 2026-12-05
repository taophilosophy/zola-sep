const root = document.documentElement;
const toggle = document.querySelector('[data-theme-toggle]');

if (/Mac|iPhone|iPad|iPod/.test(navigator.platform)) {
  root.classList.add('sep-mac');
}

function applyTheme(theme) {
  root.dataset.theme = theme;
  try {
    localStorage.setItem('sep-theme', theme);
  } catch (e) {
    /* 隐私模式忽略 */
  }
  if (toggle) {
    toggle.setAttribute('aria-label', theme === 'dark' ? '切换到浅色' : '切换到深色');
    toggle.setAttribute('title', theme === 'dark' ? '浅色' : '深色');
  }
}

if (toggle) {
  toggle.addEventListener('click', () => {
    applyTheme(root.dataset.theme === 'dark' ? 'light' : 'dark');
  });
  applyTheme(root.dataset.theme === 'dark' ? 'dark' : 'light');
}

let ticking = false;
function updateTopState() {
  root.classList.toggle('sep-at-top', window.scrollY < 8);
  ticking = false;
}

window.addEventListener('scroll', () => {
  if (!ticking) {
    ticking = true;
    window.requestAnimationFrame(updateTopState);
  }
}, { passive: true });

updateTopState();

// 渐进增强标记：CSS 与验收脚本据此判断脚本已生效
root.classList.add('sep-js');
