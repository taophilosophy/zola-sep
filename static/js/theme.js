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
