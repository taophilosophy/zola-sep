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

function headingMarks(targets) {
  return targets
    .map((target) => ({
      id: target.id,
      top: absoluteTop(target.heading),
      margin: Number.parseFloat(getComputedStyle(target.heading).scrollMarginTop) || 0
    }))
    .filter((mark) => !Number.isNaN(mark.top))
    .sort((a, b) => a.top - b.top);
}

// 取滚动位置对应的最后一个标题 id；顶部返回 null。
function markAt(marks) {
  const scrollY = window.scrollY;
  if (!marks.length || scrollY < 1) return null;
  const atBottom = scrollY + window.innerHeight >= document.documentElement.scrollHeight - 1;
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
  const asideVisible = window.matchMedia('(min-width: 80rem)');
  let activeHash = null;

  function activate(hash) {
    if (hash === activeHash) return;
    activeHash = hash;
    const current = hash ? byHash.get(safeDecode(hash.slice(1))) || [] : [];
    for (const link of links) {
      link.classList.remove('is-active');
      link.removeAttribute('aria-current');
    }
    for (const link of current) {
      link.classList.add('is-active');
      link.setAttribute('aria-current', 'location');
    }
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
  const desktop = window.matchMedia('(min-width: 60rem)');
  let activeId = null;

  // 抽屉收起（<60rem）时侧栏在视口外：不跟随滚动，避免把页面横向拖走。
  function canFollow() {
    return desktop.matches || document.documentElement.classList.contains('sep-nav-open');
  }

  function activate(id) {
    if (id === activeId) return;
    activeId = id;
    for (const target of targets) {
      const on = target.id === id;
      target.link.classList.toggle('is-active', on);
      if (on) target.link.setAttribute('aria-current', 'location');
      else target.link.removeAttribute('aria-current');
    }
    const follow = targets.find((target) => target.id === id);
    if (follow && follow.link.offsetParent && canFollow()) {
      follow.link.scrollIntoView({ block: 'nearest' });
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
  window.addEventListener('resize', schedule);

  outline?.update();
  sidebar?.update();
}
