// 目录切换：单个按钮在「原版目录」（SUMMARY）与「分类目录」（mu-lu-s）之间切换。
// 两套目录都由服务端渲染进同一侧栏（data-catalog-panel），这里只切换 hidden
// 属性并记住偏好（localStorage，键含语言，避免跨语言串味）。按钮文字显示当前
// 模式：原版目录 → 点击后切到分类目录（文字随之变为「分类目录」），再点返回。
// 没有切换按钮或只有一套目录时，本模块不做任何事。

const SWITCH = document.querySelector('[data-catalog-switch]');
const TOGGLE = SWITCH ? SWITCH.querySelector('[data-catalog-toggle]') : null;
const HOST = document.querySelector('[data-catalog-switch-host]');
const STORAGE_KEY = 'sep-catalog-mode';

function panels() {
  return HOST ? Array.from(HOST.querySelectorAll('[data-catalog-panel]')) : [];
}

function currentMode() {
  const list = panels();
  const visible = list.find((panel) => !panel.hidden);
  return visible ? visible.dataset.catalogPanel : list.length ? list[0].dataset.catalogPanel : '';
}

function setMode(mode, persist) {
  const list = panels();
  if (!list.length) return;
  const available = list.some((panel) => panel.dataset.catalogPanel === mode);
  const next = available ? mode : list[0].dataset.catalogPanel;
  for (const panel of list) {
    panel.hidden = panel.dataset.catalogPanel !== next;
  }
  if (TOGGLE) {
    const isCatalog = next === 'catalog';
    const label = isCatalog ? TOGGLE.dataset.labelCatalog : TOGGLE.dataset.labelSummary;
    if (label) TOGGLE.textContent = label;
    TOGGLE.setAttribute('aria-pressed', isCatalog ? 'true' : 'false');
    if (label) TOGGLE.title = label;
    TOGGLE.classList.toggle('is-active', isCatalog);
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

if (HOST && TOGGLE && panels().length > 1) {
  TOGGLE.addEventListener('click', () => {
    setMode(currentMode() === 'summary' ? 'catalog' : 'summary', true);
  });
  setMode(storedMode() || panels()[0].dataset.catalogPanel, false);
}
