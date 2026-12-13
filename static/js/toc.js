// 页内大纲的当前项高亮，对齐旧站的大纲跟随：右栏、窄屏下拉与左栏同页锚点共用一套逻辑。
// 判定：取文档位置不晚于“滚动位置＋标题的 scroll-margin-top＋4px”的最后一个标题；
// 页面顶部不高亮；滚到底时取最后一个标题。右栏不可见（<80rem）时不跟随滚动，
// 但左栏若含同页锚点（如分类目录页的 H1 分类），仍在抽屉里跟随高亮。

const outlineLinks = Array.from(document.querySelectorAll('.sep-toc a[href^="#"], .sep-outline a[href^="#"]'));
// 左栏同页锚点（href 以 # 开头）才参与：跨页目录条目的绝对 URL 不在此列。
const sidebarLinks = Array.from(document.querySelectorAll('.sep-sidebar-nav a[href^="#"]'));
const links = [...outlineLinks, ...sidebarLinks];

if (links.length) {
  // 畸形 % 序列会让 decodeURIComponent 抛错并中断整段大纲逻辑；解码失败保持原样。
  const safeDecode = (value) => {
    try {
      return decodeURIComponent(value);
    } catch (e) {
      return value;
    }
  };
  const byHash = new Map();
  for (const link of links) {
    const hash = safeDecode(link.hash.slice(1));
    if (!byHash.has(hash)) byHash.set(hash, []);
    byHash.get(hash).push(link);
  }

  const headings = Array.from(
    document.querySelectorAll('.sep-entry-body h1[id], .sep-entry-body h2[id], .sep-entry-body h3[id], .sep-entry-body h4[id], .sep-entry-body h5[id], .sep-entry-body h6[id]')
  ).filter((heading) => byHash.has(heading.id));
  const asideVisible = window.matchMedia('(min-width: 80rem)');

  let activeHash = null;

  function absoluteTop(element) {
    // 视口坐标 + 滚动量；不沿 offsetParent 累加，避免定位祖先与变换导致偏差。
    return element.getBoundingClientRect().top + window.scrollY;
  }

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
    const follow = current.find((link) => link.closest('.sep-toc') || link.closest('.sep-sidebar-nav'));
    if (follow && follow.offsetParent) follow.scrollIntoView({ block: 'nearest' });
  }

  function update() {
    // 右栏隐藏时仍要给左栏同页锚点跟随；两套都没有才停。
    if (!headings.length || (!asideVisible.matches && !sidebarLinks.length)) return;
    const scrollY = window.scrollY;
    const atBottom = scrollY + window.innerHeight >= document.documentElement.scrollHeight - 1;
    const marks = headings
      .map((element) => ({
        hash: '#' + element.id,
        top: absoluteTop(element),
        margin: Number.parseFloat(getComputedStyle(element).scrollMarginTop) || 0
      }))
      .filter((mark) => !Number.isNaN(mark.top))
      .sort((a, b) => a.top - b.top);
    if (!marks.length || scrollY < 1) {
      activate(null);
      return;
    }
    if (atBottom) {
      activate(marks[marks.length - 1].hash);
      return;
    }
    let chosen = null;
    for (const mark of marks) {
      if (mark.top > scrollY + mark.margin + 4) break;
      chosen = mark.hash;
    }
    activate(chosen);
  }

  let ticking = false;
  function schedule() {
    if (ticking) return;
    ticking = true;
    window.requestAnimationFrame(() => {
      update();
      ticking = false;
    });
  }

  window.addEventListener('scroll', schedule, { passive: true });
  window.addEventListener('resize', schedule);
  if (asideVisible.addEventListener) asideVisible.addEventListener('change', update);
  // 点击即高亮：右栏大纲与左栏同页锚点共用；滚动可能不产生事件（如点到当前节）。
  for (const host of [document.querySelector('.sep-toc'), document.querySelector('.sep-sidebar-nav')]) {
    host?.addEventListener('click', (event) => {
      const hash = event.target instanceof Element ? event.target.closest('a')?.hash : null;
      if (hash) activate(hash);
    });
  }
  window.addEventListener('hashchange', () => activate(window.location.hash || null));

  update();
}
