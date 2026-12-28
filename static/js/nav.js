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

// 鼠标从触发文字移进面板时，两者之间有 1.25rem 的间隙（面板贴在顶栏中线下方）。
// 指针一旦落在间隙里，「离开 details」就已经触发，面板随即收起，子项永远点不到。
// 修法：收起走一个短暂延时，期间指针回到 details 就取消；判定「离开」仍然是
// 离开整个 details（含展开的面板），所以不引入「点外面不关」的新毛病。
const FLYOUT_CLOSE_DELAY_MS = 160;

for (const flyout of flyouts) {
  let closeTimer = 0;
  const cancelClose = () => {
    if (closeTimer) {
      clearTimeout(closeTimer);
      closeTimer = 0;
    }
  };
  const scheduleClose = () => {
    cancelClose();
    closeTimer = window.setTimeout(() => {
      closeTimer = 0;
      if (!flyout.dataset.hover) return;
      flyout.dataset.hover = '';
      flyout.open = false;
    }, FLYOUT_CLOSE_DELAY_MS);
  };

  flyout.addEventListener('pointerenter', (event) => {
    if (event.pointerType !== 'mouse') return;
    cancelClose();
    for (const other of flyouts) other.dataset.hover = '';
    flyout.dataset.hover = '1';
    flyout.open = true;
  });
  flyout.addEventListener('pointerleave', (event) => {
    if (event.pointerType !== 'mouse' || !flyout.dataset.hover) return;
    scheduleClose();
  });
  // 键盘操作不经过指针：聚焦到面板内任何一项都视为「还在里面」，取消收起的倒计时。
  flyout.addEventListener('focusin', cancelClose);
  flyout.addEventListener('click', (event) => {
    // 悬停已展开时，这次点击的意图是“保持打开”，抵消 details 默认的切换；
    // 点在子项链接上则照常跳转（子项本身就是这次交互的目的）。
    if (!flyout.dataset.hover) return;
    if (!flyout.querySelector('summary')?.contains(event.target)) return;
    flyout.dataset.hover = '';
    event.preventDefault();
  });
}

/* ———— 顶栏分组：子项命中时整组高亮（含当前页在面板里时按钮保持选中） ———— */
// 只改渲染期 class 不够：子项「是否命中」由模板算（sep.nav_active），这里补的是
// 展开态下让分组按钮本身也带选中样式，读者才知道「我在这个分组里」。
for (const flyout of flyouts) {
  const activeItem = flyout.querySelector('.sep-flyout-menu a.is-active');
  if (activeItem) flyout.classList.add('is-active');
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
    // 抽屉里的侧栏在打开前不做布局测量；首次打开时再把当前项滚到视野内。
    scheduleScrollActiveIntoView();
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
    scheduleScrollActiveIntoView();
  });
}

/* ———— 窄屏导航屏（<48rem）：盖住顶栏以下视口，位于顶栏之下，汉堡按钮再点即收起。
   打开期间页面其余部分设为 inert（原生属性，同旧站），键盘与读屏只到达导航屏。 ———— */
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
/* 目录树全站与首页一致：入口页服务端先渲染当前分支（无脚本兜底），随后从首页取同一份
   完整侧栏换入。完整树约 300 KB，逐页内联会让产物增加约 1.4 GB，超过 GitHub Pages
   1 GB 上限；首页本身仍服务端渲染完整树，脚本只做一次同源文档解析。 */
const sidebar = document.querySelector('.sep-sidebar');
const navHost = document.querySelector('.sep-sidebar-nav');
let navState = {};
let navPresent = new Set();

try {
  navState = JSON.parse(sessionStorage.getItem(STORAGE_KEY) || '{}') || {};
} catch (e) {
  navState = {};
}

function persistState() {
  for (const key of Object.keys(navState)) {
    if (!navPresent.has(key)) delete navState[key];
  }
  try {
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(navState));
  } catch (e) {
    /* 隐私模式忽略 */
  }
}

function setCollapsed(group, collapsed) {
  group.classList.toggle('collapsed', collapsed);
  const caret = group.querySelector(':scope > .sep-nav-row [data-nav-caret]');
  if (!caret) return;
  const nav = group.closest('.sep-sidebar-nav');
  caret.setAttribute('aria-expanded', String(!collapsed));
  caret.setAttribute('aria-label', collapsed ? nav?.dataset.labelExpand || '' : nav?.dataset.labelCollapse || '');
}

function initGroups(host, prune = true) {
  const groups = Array.from(host.querySelectorAll('.sep-nav-group.collapsible'));
  navPresent = new Set();
  for (const group of groups) {
    const key = group.dataset.key;
    if (key) navPresent.add(key);
    // 含当前页的分组始终展开（同旧站：路由变化后含当前链接的分组自动展开）
    if (group.classList.contains('has-active')) {
      setCollapsed(group, false);
    } else if (key && key in navState) {
      setCollapsed(group, Boolean(navState[key]));
    }
    const caret = group.querySelector(':scope > .sep-nav-row [data-nav-caret]');
    caret?.addEventListener('click', () => {
      const collapsed = !group.classList.contains('collapsed');
      setCollapsed(group, collapsed);
      if (key) navState[key] = collapsed;
      persistState();
    });
  }
  if (prune) persistState();
}

/* 统一尾斜杠后比较路径；首页的 / 与 /en/ 都可命中。 */
function canonicalPath(value) {
  let end = value.length;
  while (end > 0 && value.slice(end - 1, end) === '/') end -= 1;
  const path = value.slice(0, end);
  return path === '' ? '/' : path;
}

function markCurrent(host) {
  const here = canonicalPath(location.pathname);
  for (const link of host.querySelectorAll('.sep-nav-page a[href], .sep-nav-group-link[href]')) {
    let url;
    try {
      url = new URL(link.getAttribute('href'), location.href);
    } catch (e) {
      continue;
    }
    if (url.origin !== location.origin || canonicalPath(url.pathname) !== here) continue;
    link.setAttribute('aria-current', 'page');
    const page = link.closest('.sep-nav-page');
    if (page) page.classList.add('is-active');
    else link.classList.add('is-active');
    // 分组链接本身是当前页，或当前页在分组内：整条祖先链标记 has-active。
    let group = link.closest('.sep-nav-group');
    let first = true;
    while (group) {
      group.classList.add('has-active');
      if (first && link.classList.contains('sep-nav-group-link')) group.classList.add('is-active');
      first = false;
      group = group.parentElement ? group.parentElement.closest('.sep-nav-group') : null;
    }
    break;
  }
}

/* 条目页把当前行滚到侧栏中线附近；没有当前项（首页）不动。
   用 rAF 合并并只做一次布局读取/写入：hydrate 与首屏调用可能紧邻，
   同步量 rect + scrollHeight 会强制在刚注入新侧栏时同步布局（火焰图热点）。 */
let scrollActiveQueued = false;
function scrollActiveIntoView() {
  if (!sidebar) return;
  // 窄屏抽屉关闭时侧栏不在视口内（且整棵目录树可能包含数千项）：此时测量
  // 会强制一次巨大的布局并阻塞首屏（火焰图：移动端单页 205 ms）。只在侧栏
  // 可见（桌面常驻或抽屉已打开）时定位当前项。
  if (!desktop.matches && !root.classList.contains('sep-nav-open')) return;
  const active = sidebar.querySelector('.sep-nav-page.is-active > a, .sep-nav-group.is-active > .sep-nav-row');
  if (!active) return;
  const box = sidebar.getBoundingClientRect();
  const row = active.getBoundingClientRect();
  const max = Math.max(0, sidebar.scrollHeight - sidebar.clientHeight);
  const top = Math.max(
    0,
    Math.min(
      sidebar.scrollTop + (row.top - box.top) - Math.max(0, (sidebar.clientHeight - row.height) / 2),
      max
    )
  );
  if (Math.abs(sidebar.scrollTop - top) >= 0.5) sidebar.scrollTop = top;
}

function scheduleScrollActiveIntoView() {
  if (scrollActiveQueued) return;
  scrollActiveQueued = true;
  requestAnimationFrame(() => {
    scrollActiveQueued = false;
    scrollActiveIntoView();
  });
}

async function hydrateSidebar() {
  if (!sidebar || !navHost || sidebar.dataset.expandAll === 'true') return;
  const source = sidebar.dataset.sidebarSource;
  if (!source) return;
  try {
    const response = await fetch(source, { credentials: 'same-origin' });
    if (!response.ok) throw new Error('sidebar source ' + response.status);
    const doc = new DOMParser().parseFromString(await response.text(), 'text/html');
    const fullNav = doc.querySelector('.sep-sidebar-nav .sep-nav');
    const host = navHost.querySelector('.sep-nav');
    if (!fullNav || !host) throw new Error('sidebar fragment missing');
    host.replaceWith(document.adoptNode(fullNav));
    markCurrent(navHost);
    initGroups(navHost);
    scheduleScrollActiveIntoView();
  } catch (e) {
    /* 取不到首页时保留服务端渲染的当前分支，交互不受影响 */
  }
}

if (navHost) {
  markCurrent(navHost);
  initGroups(navHost, sidebar?.dataset.expandAll === 'true');
  scheduleScrollActiveIntoView();
  void hydrateSidebar();
}
