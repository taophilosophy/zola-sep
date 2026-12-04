const dialog = document.getElementById('sep-search');
const input = dialog ? dialog.querySelector('[data-search-input]') : null;
const status = dialog ? dialog.querySelector('[data-search-status]') : null;
const results = dialog ? dialog.querySelector('[data-search-results]') : null;
const baseMeta = document.querySelector('meta[name="sep-base"]');
const siteBase = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');
const QUERY_KEY = 'sep-search-query';
const pageLang = document.documentElement.lang || '';

let pagefind = null;
let loadError = false;
let timer = 0;
let seq = 0;
let items = [];
let selected = -1;

function setStatus(text) {
  if (status) status.textContent = text;
}

async function ensurePagefind() {
  if (pagefind) return pagefind;
  if (loadError) return null;
  try {
    pagefind = await import(new URL('pagefind/pagefind.js', siteBase).href);
    if (typeof pagefind.init === 'function') await pagefind.init();
    return pagefind;
  } catch (error) {
    loadError = true;
    setStatus('搜索索引尚未生成：构建后运行 pagefind --site public。');
    return null;
  }
}

function escapeHtml(value) {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;')
    .replaceAll('"', '&quot;');
}

function setSelected(index) {
  if (!items.length) {
    selected = -1;
    if (input) input.removeAttribute('aria-activedescendant');
    return;
  }
  selected = (index + items.length) % items.length;
  Array.from(results.children).forEach((node, i) => {
    const active = i === selected;
    node.classList.toggle('is-selected', active);
    node.setAttribute('aria-selected', active ? 'true' : 'false');
  });
  if (input) input.setAttribute('aria-activedescendant', 'sep-search-item-' + selected);
  const node = results.children[selected];
  if (node && node.scrollIntoView) node.scrollIntoView({ block: 'nearest' });
}

function renderResults(data) {
  if (!results) return;
  results.innerHTML = '';
  items = data;
  selected = -1;
  data.forEach((item, index) => {
    const li = document.createElement('li');
    li.className = 'sep-search-result';
    li.id = 'sep-search-item-' + index;
    li.setAttribute('role', 'option');
    li.setAttribute('aria-selected', 'false');

    const a = document.createElement('a');
    a.href = item.url;
    a.textContent = item.meta && item.meta.title ? item.meta.title : item.url;

    const p = document.createElement('p');
    p.innerHTML = item.excerpt || '';
    li.append(a, p);
    li.addEventListener('mouseenter', () => setSelected(index));
    li.addEventListener('click', () => closeSearch());
    results.append(li);
  });
}

async function runSearch(query) {
  const q = query.trim();
  try {
    sessionStorage.setItem(QUERY_KEY, query);
  } catch (e) {
    /* 隐私模式忽略 */
  }
  if (!q) {
    if (results) results.innerHTML = '';
    items = [];
    setSelected(-1);
    setStatus('输入关键词开始搜索。索引由 Pagefind 生成。');
    return;
  }
  const pf = await ensurePagefind();
  if (!pf) return;

  const current = ++seq;
  setStatus('搜索中…');
  try {
    const search = await pf.search(q, pageLang ? { filters: { lang: pageLang } } : undefined);
    if (current !== seq) return;
    const hits = search.results.slice(0, 12);
    const data = await Promise.all(hits.map((hit) => hit.data()));
    if (current !== seq) return;
    if (!data.length) {
      if (results) results.innerHTML = '';
      items = [];
      setStatus(`没有找到“${q}”。`);
      return;
    }
    setStatus(`找到 ${search.results.length} 条结果`);
    renderResults(data);
  } catch (error) {
    setStatus('搜索失败，请稍后重试。');
  }
}

function openSearch() {
  if (!dialog) return;
  if (typeof dialog.showModal === 'function') {
    if (!dialog.open) dialog.showModal();
  } else {
    dialog.setAttribute('open', '');
  }
  if (input) {
    try {
      const saved = sessionStorage.getItem(QUERY_KEY);
      if (saved && !input.value) input.value = saved;
    } catch (e) {
      /* 隐私模式忽略 */
    }
    input.focus();
    input.select();
    if (input.value) runSearch(input.value);
  }
}

function closeSearch() {
  if (!dialog) return;
  if (typeof dialog.close === 'function') dialog.close();
  else dialog.removeAttribute('open');
}

document.querySelectorAll('[data-search-open]').forEach((button) => {
  button.addEventListener('click', openSearch);
});

if (input) {
  input.addEventListener('input', () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => runSearch(input.value), 180);
  });
  input.addEventListener('keydown', (event) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault();
      setSelected(selected + 1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      setSelected(selected - 1);
    } else if (event.key === 'Home' && items.length) {
      event.preventDefault();
      setSelected(0);
    } else if (event.key === 'End' && items.length) {
      event.preventDefault();
      setSelected(items.length - 1);
    } else if (event.key === 'Enter') {
      event.preventDefault();
      window.clearTimeout(timer);
      if (selected >= 0 && results.children[selected]) {
        const link = results.children[selected].querySelector('a');
        if (link) window.location.assign(link.href);
      } else {
        runSearch(input.value);
      }
    }
  });
}

if (dialog) {
  dialog.addEventListener('click', (event) => {
    if (event.target === dialog) closeSearch();
  });
  dialog.addEventListener('close', () => {
    if (results) results.innerHTML = '';
    items = [];
    selected = -1;
  });
}

document.addEventListener('keydown', (event) => {
  const target = event.target;
  const typing = target instanceof HTMLElement &&
    (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.isContentEditable);
  if ((event.key === 'k' || event.key === 'K') && (event.metaKey || event.ctrlKey)) {
    event.preventDefault();
    openSearch();
  } else if (event.key === '/' && !typing) {
    event.preventDefault();
    openSearch();
  }
});
