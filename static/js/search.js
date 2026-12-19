// 搜索弹窗，对齐旧站本地搜索框的行为：
// 结果按“词条 › 小节”面包屑列出；↑↓ 循环选择，回车打开，Esc 关闭；
// “详细列表”开关显示摘录并记入 localStorage；查询记入 sessionStorage；
// Mac 上 Ctrl+P / Ctrl+N 选择上一条／下一条。检索后端是 Pagefind
//（Zola 内置搜索索引不含中文分词，需自行编译，故用 Pagefind）。

const root = document.documentElement;
const dialog = document.getElementById('sep-search');
const input = dialog ? dialog.querySelector('[data-search-input]') : null;
const list = dialog ? dialog.querySelector('[data-search-results]') : null;
const loading = dialog ? dialog.querySelector('[data-search-loading]') : null;
const clearButton = dialog ? dialog.querySelector('[data-search-clear]') : null;
const detailedButton = dialog ? dialog.querySelector('[data-search-detailed]') : null;
const baseMeta = document.querySelector('meta[name="sep-base"]');
const siteBase = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');
const QUERY_KEY = 'sep-search-query';
const DETAILED_KEY = 'sep-search-detailed';
const RESULT_LIMIT = dialog && dialog.dataset.resultLimit ? Number(dialog.dataset.resultLimit) : 20;
const MAX_PAGES = dialog && dialog.dataset.maxPages ? Number(dialog.dataset.maxPages) : 10;
const textNoResults = dialog ? dialog.dataset.textNoResults || '' : '';
const textError = dialog ? dialog.dataset.textError || '' : '';

let pagefind = null;
let loadFailed = false;
let timer = 0;
let seq = 0;
let items = [];
let selected = -1;
let ignoreMouse = true;
let searching = false;
let detailed = false;

try {
  detailed = localStorage.getItem(DETAILED_KEY) === '1';
} catch (e) {
  /* 隐私模式忽略 */
}

function setBusy(busy) {
  searching = busy;
  if (loading) loading.classList.toggle('is-active', searching);
  if (list) list.setAttribute('aria-busy', searching ? 'true' : 'false');
}

function setDetailed(value) {
  detailed = value;
  if (dialog) dialog.classList.toggle('is-detailed', detailed);
  if (detailedButton) detailedButton.setAttribute('aria-pressed', String(detailed));
  try {
    localStorage.setItem(DETAILED_KEY, detailed ? '1' : '0');
  } catch (e) {
    /* 隐私模式忽略 */
  }
}

function updateClear() {
  if (clearButton) clearButton.disabled = !(input && input.value.length > 0);
}

async function ensurePagefind() {
  if (pagefind) return pagefind;
  if (loadFailed) return null;
  try {
    pagefind = await import(new URL('pagefind/pagefind.js', siteBase).href);
    if (typeof pagefind.init === 'function') await pagefind.init();
    return pagefind;
  } catch (error) {
    loadFailed = true;
    return null;
  }
}

/* Pagefind 的每条结果带 sub_results（页面本身＋命中的各小节）。按旧站的粒度
   展平成“一条结果＝一个小节”：面包屑是词条标题，主标题是小节标题。
   大词条（术语表、分类目录）的片段很大，data() 要一两秒；调用方限并发、先到先渲染，
   不把首屏结果压在一次 Promise.all 上。 */
function entriesOf(data, room) {
  const entries = [];
  const pageTitle = (data.meta && data.meta.title) || data.url;
  const subs = Array.isArray(data.sub_results) ? data.sub_results : [];
  if (subs.length > 1) {
    for (const sub of subs.slice(1)) {
      if (entries.length >= room) break;
      entries.push({ href: sub.url, title: sub.title, parents: [pageTitle], excerpt: sub.excerpt || '' });
    }
  } else if (room > 0) {
    entries.push({ href: data.url, title: pageTitle, parents: [], excerpt: data.excerpt || '' });
  }
  return entries;
}

function setSelected(index) {
  if (!items.length) {
    selected = -1;
    if (input) input.removeAttribute('aria-activedescendant');
    return;
  }
  selected = (index + items.length) % items.length;
  Array.from(list.children).forEach((node, i) => {
    const active = i === selected;
    node.classList.toggle('is-selected', active);
    node.setAttribute('aria-selected', active ? 'true' : 'false');
  });
  if (input) input.setAttribute('aria-activedescendant', 'sep-search-item-' + selected);
  const node = list.children[selected];
  if (node && node.scrollIntoView) node.scrollIntoView({ block: 'nearest' });
}

/* Pagefind 的 excerpt 是转义 HTML，正常只含 <mark>；仍按白名单重建，
   不把索引内容直接交给 innerHTML（纵深防御）。 */
function excerptFragment(html) {
  const parsed = new DOMParser().parseFromString(html, 'text/html');
  const out = document.createDocumentFragment();
  const walk = (node) => {
    for (const child of node.childNodes) {
      if (child.nodeType === Node.TEXT_NODE) {
        out.append(document.createTextNode(child.textContent));
      } else if (child.nodeType === Node.ELEMENT_NODE) {
        if (child.tagName === 'MARK') {
          const mark = document.createElement('mark');
          mark.textContent = child.textContent;
          out.append(mark);
        } else {
          walk(child);
        }
      }
    }
  };
  walk(parsed.body);
  return out;
}

/* Pagefind 的词扩展是双向的：索引词以查询词为前缀（正常前缀检索），以及
   查询词以索引词为前缀时回退到最长索引词。后一种会把 zzzz 召回成含单字母
   z 的页面（zh 索引里公式与 A–Z 列表都留下单字母词元），qqqq、thesaurus
   之类同理。公开 API 不给命中词串，故用可复核的两类证据收窄：
   - 直接证据：正文或标题里有词以查询词开头（正常前缀扩展）；
   - 同词干证据：页面出现在以查询词做的精确搜索结果里。Pagefind 的精确搜索
     按词干归一并取交集，running 与 run／runs 结果集相同，能保留词形变化。
   两者皆无即视为截断回退，整页丢弃。中文／日文／泰文按字或词典分词索引，
   精确结果只是前缀结果的子集（哈贝马斯 7 条 vs 精确 5 条），故查询含 CJK
   时整门跳过。 */
const TERM_PUNCTUATION = /[\p{Pd}\p{Pe}\p{Pf}\p{Pi}\p{Po}\p{Ps}]+/gu;
const CJK_TEXT = /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}]/u;
const WORD_SPLIT = /[^\p{L}\p{N}'’\p{Pd}]+/u;

function normalizeWord(text) {
  return String(text)
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .replace(TERM_PUNCTUATION, '')
    .toLocaleLowerCase();
}

function textWords(text) {
  return String(text || '')
    .split(WORD_SPLIT)
    .map(normalizeWord)
    .filter(Boolean);
}

function createMatchGate(pf, query) {
  const terms = String(query).split(/\s+/).map(normalizeWord).filter(Boolean);
  if (!terms.length || terms.some((term) => CJK_TEXT.test(term))) return null;
  const exactSets = new Map();
  const exactSet = (term) => {
    if (!exactSets.has(term)) {
      exactSets.set(term, pf.search('"' + term + '"').then(
        (result) => new Set(result.results.map((hit) => hit.id)),
        () => null,
      ));
    }
    return exactSets.get(term);
  };
  return async (hit, data) => {
    const words = textWords(data.content);
    if (data.meta && data.meta.title) words.push(...textWords(data.meta.title));
    for (const term of terms) {
      if (words.some((word) => word.startsWith(term))) return true;
    }
    for (const term of terms) {
      const ids = await exactSet(term);
      // 探测失败时宁可保留：不能因为门自身出错把有结果变成无结果。
      if (ids === null || ids.has(hit.id)) return true;
    }
    return false;
  };
}

function renderResults(data) {
  if (!list) return;
  list.innerHTML = '';
  items = data;
  const query = input ? input.value.trim() : '';

  if (!data.length) {
    setSelected(-1);
    if (query) {
      const empty = document.createElement('li');
      empty.className = 'sep-search-empty';
      empty.textContent = textNoResults + ' ';
      const strong = document.createElement('strong');
      strong.textContent = query;
      empty.append(strong);
      list.append(empty);
    }
    return;
  }

  data.forEach((item, index) => {
    const li = document.createElement('li');
    li.id = 'sep-search-item-' + index;
    li.setAttribute('role', 'option');
    li.setAttribute('aria-selected', 'false');

    const link = document.createElement('a');
    link.className = 'sep-search-result';
    link.href = item.href;
    link.setAttribute('aria-label', [...item.parents, item.title].join(' > '));
    link.dataset.index = String(index);

    const box = document.createElement('div');
    const titles = document.createElement('div');
    titles.className = 'sep-search-titles';
    const mark = document.createElement('span');
    mark.className = 'sep-search-mark';
    mark.textContent = '#';
    titles.append(mark);
    for (const parent of item.parents) {
      const part = document.createElement('span');
      part.className = 'sep-search-title';
      const text = document.createElement('span');
      text.className = 'text';
      text.textContent = parent;
      part.append(text);
      titles.append(part);
    }
    const main = document.createElement('span');
    main.className = 'sep-search-title main';
    const mainText = document.createElement('span');
    mainText.className = 'text';
    mainText.textContent = item.title;
    main.append(mainText);
    titles.append(main);
    box.append(titles);

    if (item.excerpt) {
      const wrap = document.createElement('div');
      wrap.className = 'sep-search-excerpt';
      wrap.append(excerptFragment(item.excerpt));
      box.append(wrap);
    }

    link.append(box);
    link.addEventListener('mouseenter', () => {
      if (!ignoreMouse) setSelected(index);
    });
    link.addEventListener('focus', () => setSelected(index));
    link.addEventListener('click', () => closeSearch());
    li.append(link);
    list.append(li);
  });
  setSelected(0);
}

async function runSearch(query) {
  const q = query.trim();
  try {
    sessionStorage.setItem(QUERY_KEY, query);
  } catch (e) {
    /* 隐私模式忽略 */
  }
  updateClear();
  if (!list) return;
  const current = ++seq;

  if (!q) {
    list.innerHTML = '';
    items = [];
    setSelected(-1);
    return;
  }

  setBusy(true);
  const pf = await ensurePagefind();
  if (current !== seq) return;
  if (!pf) {
    setBusy(false);
    items = [];
    list.innerHTML = '';
    const empty = document.createElement('li');
    empty.className = 'sep-search-empty';
    empty.textContent = textError;
    list.append(empty);
    return;
  }

  try {
    const search = await pf.search(q);
    if (current !== seq) return;
    const gate = createMatchGate(pf, q);
    // 大词条（术语表、人名表、分类目录）的片段一两秒一份；只取前 10 页，条目仍截到 RESULT_LIMIT
    const hits = search.results.slice(0, Math.min(RESULT_LIMIT, MAX_PAGES));
    const batch = [];
    let next = 0;
    const worker = async () => {
      while (next < hits.length) {
        const index = next++;
        let data;
        try {
          data = await hits[index].data();
        } catch (error) {
          continue;
        }
        if (current !== seq) return;
        if (gate && !(await gate(hits[index], data))) continue;
        if (current !== seq) return;
        batch.push(...entriesOf(data, RESULT_LIMIT - batch.length));
        if (batch.length >= RESULT_LIMIT) return;
        renderResults(batch.slice(0, RESULT_LIMIT));
      }
    };
    await Promise.all(Array.from({ length: Math.min(6, hits.length) }, worker));
    if (current !== seq) return;
    renderResults(batch.slice(0, RESULT_LIMIT));
  } catch (error) {
    if (current !== seq) return;
    items = [];
    list.innerHTML = '';
    const empty = document.createElement('li');
    empty.className = 'sep-search-empty';
    empty.textContent = textError;
    list.append(empty);
  } finally {
    if (current === seq) setBusy(false);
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
    updateClear();
    input.focus();
    input.select();
    if (input.value) void runSearch(input.value);
  }
}

function closeSearch() {
  if (!dialog) return;
  if (typeof dialog.close === 'function') dialog.close();
  else dialog.removeAttribute('open');
}

function isMacCtrl(event) {
  return event.ctrlKey && !event.altKey && !event.metaKey && !event.shiftKey && root.classList.contains('sep-mac');
}

document.querySelectorAll('[data-search-open]').forEach((button) => {
  button.addEventListener('click', openSearch);
});

if (input) {
  input.addEventListener('input', () => {
    window.clearTimeout(timer);
    timer = window.setTimeout(() => runSearch(input.value), 200);
  });
  input.addEventListener('keydown', (event) => {
    if (event.key === 'Escape') {
      // Chrome 对 type=search 的第一次 Esc 只清空输入，弹窗不关；按弹窗惯例
      // 统一为一次 Esc 关闭（清空交给清空按钮）。
      event.preventDefault();
      closeSearch();
    } else if (event.key === 'ArrowDown') {
      event.preventDefault();
      ignoreMouse = true;
      setSelected(selected + 1);
    } else if (event.key === 'ArrowUp') {
      event.preventDefault();
      ignoreMouse = true;
      setSelected(selected - 1);
    } else if (event.key === 'Enter') {
      if (event.isComposing) return;
      event.preventDefault();
      const item = items[selected];
      if (item) {
        closeSearch();
        window.location.assign(item.href);
      }
    } else if ((event.key === 'p' || event.key === 'P') && isMacCtrl(event)) {
      event.preventDefault();
      ignoreMouse = true;
      setSelected(selected - 1);
    } else if ((event.key === 'n' || event.key === 'N') && isMacCtrl(event)) {
      event.preventDefault();
      ignoreMouse = true;
      setSelected(selected + 1);
    }
  });
}

if (list) {
  list.addEventListener('mousemove', () => {
    ignoreMouse = false;
  });
}

if (clearButton) {
  clearButton.addEventListener('click', () => {
    if (!input) return;
    window.setTimeout(() => {
      input.value = '';
      input.focus();
      void runSearch('');
    });
  });
}

if (detailedButton) {
  detailedButton.addEventListener('click', () => {
    // 有结果即可切换（旧站要求先有选中项；这里放宽，避免结果刚渲染时的竞态）
    if (items.length) setDetailed(!detailed);
  });
}

if (dialog) {
  dialog.addEventListener('click', (event) => {
    // 移动端弹窗整屏，没有可点的 backdrop：落在搜索栏与结果条目之外的点击都视为“返回”，
    // 点空白、点结果列表空白处、点底部快捷键提示均可关闭（结果链接自身在 click 里关闭）。
    if (event.target.closest('.sep-search-bar, .sep-search-result')) return;
    closeSearch();
  });
  dialog.addEventListener('close', () => {
    if (list) list.innerHTML = '';
    items = [];
    selected = -1;
  });
}

setDetailed(detailed);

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
