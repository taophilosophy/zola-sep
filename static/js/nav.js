// 导航交互：侧栏抽屉、侧栏分组折叠与状态记忆、details 浮层（语言、导航下拉、大纲下拉）的开合、
// 窄屏导航屏。结构本身（details、dialog、锚点）不依赖本文件；这里只补原生没有的行为：
// 抽屉开合、跨页记忆、鼠标悬停展开、点击外部与 Esc 关闭。

const root = document.documentElement;
const STORAGE_KEY = 'sep:sidebar';

/* ———— details 浮层：点击外部与 Esc 关闭 ———— */
const dismissibles = Array.from(document.querySelectorAll('details[data-dismiss]'));

for (const details of dismissibles) {
  const summary = details.querySelector('summary');
  if (summary) {
    summary.setAttribute('aria-expanded', String(details.open));
    details.addEventListener('toggle', () => summary.setAttribute('aria-expanded', String(details.open)));
  }
}

document.addEventListener('pointerdown', (event) => {
  for (const details of dismissibles) {
    if (details.open && !details.contains(event.target)) details.open = false;
  }
});

document.addEventListener('keydown', (event) => {
  if (event.key !== 'Escape') return;
  for (const details of dismissibles) {
    if (!details.open) continue;
    details.open = false;
    details.querySelector('summary')?.focus();
  }
});

/* ———— 顶栏下拉：鼠标悬停即展开；悬停展开后的首次点击不把它收起 ———— */
const flyouts = Array.from(document.querySelectorAll('.sep-topnav .sep-flyout'));

for (const flyout of flyouts) {
  flyout.addEventListener('pointerenter', (event) => {
    if (event.pointerType !== 'mouse') return;
    for (const other of flyouts) other.dataset.hover = '';
    flyout.dataset.hover = '1';
    flyout.open = true;
  });
  flyout.addEventListener('pointerleave', (event) => {
    if (event.pointerType !== 'mouse' || !flyout.dataset.hover) return;
    flyout.dataset.hover = '';
    flyout.open = false;
  });
  flyout.addEventListener('click', (event) => {
    // 悬停已展开时，这次点击的意图是“保持打开”，抵消 details 默认的切换
    if (!flyout.dataset.hover || !flyout.querySelector('summary')?.contains(event.target)) return;
    flyout.dataset.hover = '';
    event.preventDefault();
  });
}

/* ———— 侧栏抽屉（<60rem）：打开侧栏的按钮、遮罩、Esc ———— */
const sidebarToggles = Array.from(document.querySelectorAll('[data-sidebar-toggle]'));
const scrim = document.querySelector('[data-sidebar-close]');
const desktop = window.matchMedia('(min-width: 60rem)');
let sidebarTrigger = null;

function setSidebarOpen(open) {
  root.classList.toggle('sep-nav-open', open);
  for (const button of sidebarToggles) button.setAttribute('aria-expanded', String(open));
  if (scrim) scrim.hidden = !open;
  if (open) {
    document.getElementById('sep-sidebar-nav')?.focus({ preventScroll: true });
  } else if (sidebarTrigger) {
    sidebarTrigger.focus({ preventScroll: true });
    sidebarTrigger = null;
  }
}

for (const button of sidebarToggles) {
  button.addEventListener('click', () => {
    const open = !root.classList.contains('sep-nav-open');
    sidebarTrigger = open ? button : null;
    setSidebarOpen(open);
  });
}

if (scrim) scrim.addEventListener('click', () => setSidebarOpen(false));

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape' && root.classList.contains('sep-nav-open')) setSidebarOpen(false);
});

document.querySelectorAll('.sep-sidebar a').forEach((link) => {
  link.addEventListener('click', () => {
    if (!desktop.matches) setSidebarOpen(false);
  });
});

if (desktop.addEventListener) {
  desktop.addEventListener('change', (event) => {
    if (event.matches) setSidebarOpen(false);
  });
}

/* ———— 窄屏导航屏（<48rem）：盖住顶栏以下视口，位于顶栏之下，汉堡按钮再点即收起。
   打开期间页面其余部分设为 inert（原生属性，同 VitePress），键盘与读屏只到达导航屏。 ———— */
const screen = document.getElementById('sep-nav-screen');
const screenToggle = document.querySelector('[data-nav-screen-toggle]');

if (screen && screenToggle) {
  const tablet = window.matchMedia('(min-width: 48rem)');
  const behind = Array.from(document.querySelectorAll('.sep-skip, .sep-local-nav, .sep-layout, .sep-footer'));

  function setScreenOpen(open) {
    screen.hidden = !open;
    screenToggle.setAttribute('aria-expanded', String(open));
    root.classList.toggle('sep-screen-open', open);
    for (const element of behind) {
      if (open) element.setAttribute('inert', '');
      else element.removeAttribute('inert');
    }
    if (open) screen.querySelector('a, summary')?.focus({ preventScroll: true });
    else screenToggle.focus({ preventScroll: true });
  }

  screenToggle.addEventListener('click', () => setScreenOpen(screen.hidden));
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && !screen.hidden) setScreenOpen(false);
  });
  if (tablet.addEventListener) {
    tablet.addEventListener('change', (event) => {
      if (event.matches && !screen.hidden) setScreenOpen(false);
    });
  }
}

/* ———— 侧栏分组折叠：手动状态记入 sessionStorage，同一标签页内的后续页面沿用 ———— */
const groups = Array.from(document.querySelectorAll('.sep-nav-group.collapsible'));

if (groups.length) {
  const nav = document.querySelector('.sep-sidebar-nav');
  const labelCollapse = nav?.dataset.labelCollapse || '';
  const labelExpand = nav?.dataset.labelExpand || '';
  const present = new Set();
  let state = {};

  try {
    state = JSON.parse(sessionStorage.getItem(STORAGE_KEY) || '{}') || {};
  } catch (e) {
    state = {};
  }

  function write() {
    for (const key of Object.keys(state)) {
      if (!present.has(key)) delete state[key];
    }
    try {
      sessionStorage.setItem(STORAGE_KEY, JSON.stringify(state));
    } catch (e) {
      /* 隐私模式忽略 */
    }
  }

  function setCollapsed(group, collapsed) {
    group.classList.toggle('collapsed', collapsed);
    const caret = group.querySelector(':scope > .sep-nav-row [data-nav-caret]');
    if (!caret) return;
    caret.setAttribute('aria-expanded', String(!collapsed));
    caret.setAttribute('aria-label', collapsed ? labelExpand : labelCollapse);
  }

  for (const group of groups) {
    const key = group.dataset.key;
    present.add(key);
    // 含当前页的分组始终展开（同 VitePress：路由变化后含当前链接的分组自动展开）
    if (group.classList.contains('has-active')) {
      setCollapsed(group, false);
    } else if (key in state) {
      setCollapsed(group, state[key]);
    }
    const caret = group.querySelector(':scope > .sep-nav-row [data-nav-caret]');
    caret?.addEventListener('click', () => {
      const collapsed = !group.classList.contains('collapsed');
      setCollapsed(group, collapsed);
      state[key] = collapsed;
      write();
    });
  }
  write();
}
