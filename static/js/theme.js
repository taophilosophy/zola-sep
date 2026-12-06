const root = document.documentElement;
const toggle = document.querySelector('[data-theme-toggle]');

const platform = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
if (/Mac|iPhone|iPad|iPod/.test(platform)) {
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
