const dialog = document.getElementById('sep-search');
const input = dialog ? dialog.querySelector('[data-search-input]') : null;
const status = dialog ? dialog.querySelector('[data-search-status]') : null;
const results = dialog ? dialog.querySelector('[data-search-results]') : null;
const baseMeta = document.querySelector('meta[name="sep-base"]');
const siteBase = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');

let pagefind = null;
let loadError = false;
let timer = 0;
let seq = 0;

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

function renderResults(items) {
  if (!results) return;
  results.innerHTML = '';
  for (const item of items) {
    const li = document.createElement('li');
    li.className = 'sep-search-result';
    const a = document.createElement('a');
    a.href = item.url;
    a.textContent = item.meta && item.meta.title ? item.meta.title : item.url;
    const p = document.createElement('p');
    p.innerHTML = item.excerpt || '';
    li.append(a, p);
    results.append(li);
  }
}

async function runSearch(query) {
  const q = query.trim();
  if (!q) {
    if (results) results.innerHTML = '';
    setStatus('输入关键词开始搜索。索引由 Pagefind 生成。');
    return;
  }
  const pf = await ensurePagefind();
  if (!pf) return;

  const current = ++seq;
  setStatus('搜索中…');
  try {
    const search = await pf.search(q);
    if (current !== seq) return;
    const hits = search.results.slice(0, 12);
    const data = await Promise.all(hits.map((hit) => hit.data()));
    if (current !== seq) return;
    if (!data.length) {
      if (results) results.innerHTML = '';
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
    input.focus();
    input.select();
  }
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
    if (event.key === 'Enter') {
      event.preventDefault();
      window.clearTimeout(timer);
      runSearch(input.value);
    }
  });
}

if (dialog) {
  dialog.addEventListener('click', (event) => {
    if (event.target === dialog) dialog.close();
  });
  dialog.addEventListener('close', () => {
    if (results) results.innerHTML = '';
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
