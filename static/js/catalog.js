// 目录切换：在 SUMMARY 目录与分类目录之间切换。
// 两套目录都由服务端渲染进同一侧栏（data-catalog-panel），这里只切换
// hidden 属性并记住偏好（localStorage，键含语言，避免跨语言串味）。
// 没有切换按钮或只有一套目录时，本模块不做任何事。

const SWITCH = document.querySelector('[data-catalog-switch]');
const HOST = document.querySelector('[data-catalog-switch-host]');
const STORAGE_KEY = 'sep-catalog-mode';

function panels() {
  return HOST ? Array.from(HOST.querySelectorAll('[data-catalog-panel]')) : [];
}

function setMode(mode, persist) {
  const list = panels();
  if (!list.length) return;
  const available = list.some((panel) => panel.dataset.catalogPanel === mode);
  const next = available ? mode : list[0].dataset.catalogPanel;
  for (const panel of list) {
    panel.hidden = panel.dataset.catalogPanel !== next;
  }
  if (SWITCH) {
    for (const button of SWITCH.querySelectorAll('[data-catalog-mode]')) {
      const active = button.dataset.catalogMode === next;
      button.classList.toggle('is-active', active);
      button.setAttribute('aria-pressed', active ? 'true' : 'false');
    }
  }
  if (persist) {
    try {
      localStorage.setItem(`${STORAGE_KEY}:${document.documentElement.lang || ''}`, next);
    } catch {
      /* 隐私模式下写入失败不影响切换 */
    }
  }
}

function storedMode() {
  try {
    return localStorage.getItem(`${STORAGE_KEY}:${document.documentElement.lang || ''}`);
  } catch {
    return null;
  }
}

if (HOST && panels().length > 1) {
  if (SWITCH) {
    SWITCH.addEventListener('click', (event) => {
      const button = event.target.closest('[data-catalog-mode]');
      if (!button) return;
      setMode(button.dataset.catalogMode, true);
    });
  }
  setMode(storedMode() || panels()[0].dataset.catalogPanel, false);
}
