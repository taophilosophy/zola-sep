// 目录切换：在「原版目录」（SUMMARY）与「分类目录」（mu-lu-s）之间切换。
// 两套目录都由服务端渲染进同一侧栏（data-catalog-panel），这里只切换 hidden
// 属性并记住偏好（localStorage，键含语言，避免跨语言串味）。按钮文字显示当前
// 模式：原版目录 → 点击后切到分类目录（文字随之变为「分类目录」），再点返回。
// 按钮有两处（桌面顶栏动作组、窄屏侧栏抽屉顶部），文案与状态同步；
// 没有切换按钮或只有一套目录时，本模块不做任何事。

const HOST = document.querySelector('[data-catalog-switch-host]');
const TOGGLES = Array.from(document.querySelectorAll('[data-catalog-toggle]'));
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
  const isCatalog = next === 'catalog';
  for (const toggle of TOGGLES) {
    const label = isCatalog ? toggle.dataset.labelCatalog : toggle.dataset.labelSummary;
    if (label) toggle.textContent = label;
    toggle.setAttribute('aria-pressed', isCatalog ? 'true' : 'false');
    if (label) toggle.title = label;
    toggle.classList.toggle('is-active', isCatalog);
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

if (HOST && TOGGLES.length && panels().length > 1) {
  for (const toggle of TOGGLES) {
    toggle.addEventListener('click', () => {
      setMode(currentMode() === 'summary' ? 'catalog' : 'summary', true);
    });
  }
  setMode(storedMode() || panels()[0].dataset.catalogPanel, false);
}
