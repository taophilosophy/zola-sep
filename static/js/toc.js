// 页内当前项高亮：右栏大纲（.sep-toc / .sep-outline）与左栏同页锚点（.sep-sidebar-nav）
// 各用一套判定，互不干扰。
// 共同规则：取文档位置不晚于“滚动位置＋标题的 scroll-margin-top＋4px”的最后一个标题；
// 页面顶部不高亮；滚到底时取最后一个标题。
// 右栏：按精确标题匹配（大纲只列 2–3 级标题），右栏不可见（<80rem）时不跟随滚动。
// 左栏：同页锚点通常指向 H1 分类，滚到该分类下的任意小标题时仍高亮所属 H1，
// 因此在窄屏抽屉打开时也跟随。

const safeDecode = (value) => {
  // 畸形 % 序列会让 decodeURIComponent 抛错并中断整段逻辑；解码失败保持原样。
  try {
    return decodeURIComponent(value);
  } catch (e) {
    return value;
  }
};

function absoluteTop(element) {
  // 视口坐标 + 滚动量；不沿 offsetParent 累加，避免定位祖先与变换导致偏差。
  return element.getBoundingClientRect().top + window.scrollY;
}

// 标题位置只在布局变化时测量（resize、字体加载、图片/MathJax 排版）。滚动时
// 复用缓存：旧实现每个滚动帧对全部标题读 getBoundingClientRect + getComputedStyle，
// 火焰图显示长词条单页可达 30–40 ms（移动端 4× 降速更明显）。
const markTargets = [];
let documentHeight = 0;

function headingMarks(targets) {
  if (targets.__sepMarks) return targets.__sepMarks;
  const marks = targets
    .map((target) => {
      const margin = Number.parseFloat(getComputedStyle(target.heading).scrollMarginTop) || 0;
      return { id: target.id, top: absoluteTop(target.heading), margin };
    })
    .filter((mark) => !Number.isNaN(mark.top))
    .sort((a, b) => a.top - b.top);
  targets.__sepMarks = marks;
  return marks;
}

function invalidateMarks() {
  for (const targets of markTargets) targets.__sepMarks = undefined;
  documentHeight = 0;
}

// 取滚动位置对应的最后一个标题 id；顶部返回 null。
function markAt(marks) {
  const scrollY = window.scrollY;
  if (!marks.length || scrollY < 1) return null;
  if (!documentHeight) documentHeight = document.documentElement.scrollHeight;
  const atBottom = scrollY + window.innerHeight >= documentHeight - 1;
  if (atBottom) return marks[marks.length - 1].id;
  let chosen = null;
  for (const mark of marks) {
    if (mark.top > scrollY + mark.margin + 4) break;
    chosen = mark.id;
  }
  return chosen;
}

/* ———— 右栏大纲 ———— */
function createOutline(links) {
  if (!links.length) return null;
  const byHash = new Map();
  for (const link of links) {
    const hash = safeDecode(link.hash.slice(1));
    if (!byHash.has(hash)) byHash.set(hash, []);
    byHash.get(hash).push(link);
  }
  const headings = Array.from(
    document.querySelectorAll('.sep-entry-body h1[id], .sep-entry-body h2[id], .sep-entry-body h3[id], .sep-entry-body h4[id], .sep-entry-body h5[id], .sep-entry-body h6[id]')
  ).filter((heading) => byHash.has(heading.id));
  const targets = headings.map((heading) => ({ id: heading.id, heading }));
  markTargets.push(targets);
  const asideVisible = window.matchMedia('(min-width: 80rem)');
  let activeHash = null;
  let activeLinks = [];

  function activate(hash) {
    if (hash === activeHash) return;
    activeHash = hash;
    for (const link of activeLinks) {
      link.classList.remove('is-active');
      link.removeAttribute('aria-current');
    }
    const current = hash ? byHash.get(safeDecode(hash.slice(1))) || [] : [];
    for (const link of current) {
      link.classList.add('is-active');
      link.setAttribute('aria-current', 'location');
    }
    activeLinks = current;
    const follow = current.find((link) => link.closest('.sep-toc'));
    if (follow && follow.offsetParent) follow.scrollIntoView({ block: 'nearest' });
  }

  function update() {
    if (!asideVisible.matches) return;
    const id = markAt(headingMarks(targets));
    activate(id ? '#' + id : null);
  }

  function bind() {
    if (asideVisible.addEventListener) asideVisible.addEventListener('change', update);
    document.querySelector('.sep-toc')?.addEventListener('click', (event) => {
      const hash = event.target instanceof Element ? event.target.closest('a')?.hash : null;
      if (hash) activate(hash);
    });
    // 只处理大纲里有的锚点；点左栏 H1 等其它锚点不清空大纲高亮。
    window.addEventListener('hashchange', () => {
      const hash = safeDecode((window.location.hash || '').slice(1));
      if (hash && byHash.has(hash)) activate('#' + hash);
    });
  }

  return { update, bind };
}

/* ———— 左栏同页锚点（如分类目录页的 H1 分类） ———— */
function createSidebar(links) {
  if (!links.length) return null;
  const targets = links
    .map((link) => {
      const id = safeDecode(link.hash.slice(1));
      const heading = id ? document.getElementById(id) : null;
      return heading ? { id, heading, link } : null;
    })
    .filter(Boolean);
  if (!targets.length) return null;
  markTargets.push(targets);
  const desktop = window.matchMedia('(min-width: 60rem)');
  let activeId = null;
  let activeLink = null;

  // 抽屉收起（<60rem）时侧栏在视口外：不跟随滚动，避免把页面横向拖走。
  function canFollow() {
    return desktop.matches || document.documentElement.classList.contains('sep-nav-open');
  }

  function activate(id) {
    if (id === activeId) return;
    activeId = id;
    if (activeLink) {
      activeLink.classList.remove('is-active');
      activeLink.removeAttribute('aria-current');
    }
    const follow = targets.find((target) => target.id === id);
    activeLink = follow ? follow.link : null;
    if (activeLink) {
      activeLink.classList.add('is-active');
      activeLink.setAttribute('aria-current', 'location');
      if (activeLink.offsetParent && canFollow()) {
        activeLink.scrollIntoView({ block: 'nearest' });
      }
    }
  }

  function update() {
    activate(markAt(headingMarks(targets)));
  }

  function bind() {
    document.querySelector('.sep-sidebar-nav')?.addEventListener('click', (event) => {
      const link = event.target instanceof Element ? event.target.closest('a[href^="#"]') : null;
      const id = link ? safeDecode(link.hash.slice(1)) : '';
      if (id) activate(id);
    });
    window.addEventListener('hashchange', () => {
      const id = safeDecode((window.location.hash || '').slice(1));
      if (id) activate(id);
    });
  }

  return { update, bind };
}

const outline = createOutline(Array.from(document.querySelectorAll('.sep-toc a[href^="#"], .sep-outline a[href^="#"]')));
const sidebar = createSidebar(Array.from(document.querySelectorAll('.sep-sidebar-nav a[href^="#"]')));

if (outline || sidebar) {
  outline?.bind();
  sidebar?.bind();

  let ticking = false;
  function schedule() {
    if (ticking) return;
    ticking = true;
    window.requestAnimationFrame(() => {
      outline?.update();
      sidebar?.update();
      ticking = false;
    });
  }

  window.addEventListener('scroll', schedule, { passive: true });
  window.addEventListener('resize', () => {
    invalidateMarks();
    schedule();
  });
  const refresh = () => {
    invalidateMarks();
    schedule();
  };
  window.addEventListener('load', refresh);
  if (document.fonts) {
    const ready = document.fonts.ready;
    if (typeof ready?.then === 'function') ready.then(refresh).catch(() => {});
  }
  // 图片懒加载、MathJax 排版、字体替换以及内容级分段渲染（content-visibility）
  // 展开屏外块都会改变标题位置：高度变化时只失效缓存，下一帧再测量并刷新高亮。
  // 分段渲染下滚动到目标章节时目标块才补算真实高度，只失效不刷新会让高亮
  // 停留在上一节，直到下一次滚动。
  if (typeof ResizeObserver === 'function' && document.body) {
    new ResizeObserver(refresh).observe(document.body);
  }

  outline?.update();
  sidebar?.update();
}
