const body = document.querySelector('.sep-entry-body');
if (body) {
  const text = body.textContent || '';
  // 构建器把识别出的公式统一包成 span.sep-math，运行期只认这个类名；
  // $...$ 保留给独立使用主题、没有构建器标记的站点作兜底。
  // 不要用正则认 \( / \[：Markdown 链接文字里的转义方括号会被误判成公式。
  const hasMath = body.querySelector('.sep-math') || /\$[^$\n]+\$/.test(text);
  if (hasMath && !window.MathJax) {
    const cfgMeta = document.querySelector('meta[name="sep-mathjax"]');
    const baseMeta = document.querySelector('meta[name="sep-base"]');
    const siteBase = (baseMeta && baseMeta.content ? baseMeta.content : '/').replace(/\/?$/, '/');
    const src = cfgMeta && cfgMeta.content ? cfgMeta.content : new URL('mathjax/tex-svg.js', siteBase).href;

    window.MathJax = {
      tex: {
        inlineMath: [['$', '$'], ['\\(', '\\)']],
        displayMath: [['$$', '$$'], ['\\[', '\\]']]
      },
      // MathJax 4 的 tex-svg 单文件不再包含 Safe 扩展（ui/safe 需单独分发并
      // 配置 loader.load），继续写 options.safe 会触发 "Invalid option" 控制台
      // 告警。公式来自受控内容层，站点 CSP 为 script-src 'self'，故不设该项。
      // MathJax 4 的动态字形分片默认取 cdn.jsdelivr.net（连 4.1.3 的 tex-svg.js
      // 也只内嵌基础字形）；站点 CSP 为 script-src 'self'，故把 fonts 前缀指到
      // 随主题分发的 @mathjax/mathjax-newcm-font 包，字形全部本地加载。
      loader: {
        paths: { fonts: new URL('mathjax/fonts', siteBase).href.replace(/\/$/, '') }
      },
      svg: { fontCache: 'global' },
      startup: { typeset: false }
    };

    // MathJax 的渲染是**分批**的：每批产出若干 mjx-container，typesetPromise
    // 结束前 axe/读屏就可能扫到中间态。只靠"排版完成后扫一遍"会漏——实测
    // 4 次加载里 3 次漏 3 个未命名 svg。改用 MutationObserver 兜底：
    // svg 一出现就命名，不依赖任何完成时序。观察 childList（setAttribute
    // 不触发），命名过程自身不会造成回调风暴。
    // attributeFilter 也是必需的：MathJax 会在节点插入**之后**的某个任务里
    // 重设 svg 的 role="img"，把降级的 presentation 盖回去；只看 childList
    // 就永远追不上这个后手（实测 math-fallback 每两轮漏 1 个 4.221ex 的 svg）。
    // 性能：不能每次回调都扫全页所有 mjx-container（大词条可达数百个、每个要读
    // assistive MathML 文本）；记录变更涉及的容器，合并到一个微任务里只处理
    // 尚未命名的容器（火焰图基线：labelMathSvg 在 5 个公式页 1.99 s / 降速 11 s）。
    const mathObserver = new MutationObserver((records) => {
      for (const record of records) queueMathContainers(record);
      scheduleMathLabel();
    });
    mathObserver.observe(document.documentElement, {
      childList: true,
      subtree: true,
      attributes: true,
      attributeFilter: ['role', 'aria-label']
    });

    const script = document.createElement('script');
    script.src = src;
    script.async = true;
    let resolveMathReady;
    window.__sepMathReady = new Promise((resolve) => {
      resolveMathReady = resolve;
    });
    script.addEventListener('load', () => {
      const startup = window.MathJax && window.MathJax.startup;
      if (startup && startup.promise) {
        startup.promise
          .then(() => window.MathJax.typesetPromise())
          .then(labelMathSvg)
          .catch(() => {})
          .then(() => resolveMathReady());
      } else {
        resolveMathReady();
      }
    });
    script.addEventListener('error', () => resolveMathReady());
    document.head.append(script);
  }
}

// 给 MathJax 产出的 SVG 补可访问名（axe svg-img-alt serious 的根因修复）。
// MathJax 的 SVG 输出带 role="img" 却不带 aria-label；语义在旁边的
// mjx-assistive-mml（隐藏的 MathML）里。用 MathML 的语义给 SVG 命名，
// 比凭空造一句描述更忠实：那个文本就是 TeX 的规范读法。
// 读序：assistive MathML 的 aria-label → 其文本 → 容器的 aria-label →
// 容器文本。全部拿不到时降级 role="presentation"，让语义留在 MathML 上，
// 而不是留一个无名的 role="img"（那正是 axe 要抓的违规）。
let labeling = false;
const pendingMath = new Set();
let mathFlushQueued = false;

function queueNodeMath(node) {
  if (!node || node.nodeType !== 1) return;
  if (node.matches && node.matches('mjx-container')) pendingMath.add(node);
  const owner = node.closest ? node.closest('mjx-container') : null;
  if (owner) pendingMath.add(owner);
  if (node.querySelectorAll) {
    for (const container of node.querySelectorAll('mjx-container')) pendingMath.add(container);
  }
}

function queueMathContainers(record) {
  if (record.type === 'childList') {
    for (const node of record.addedNodes) queueNodeMath(node);
    queueNodeMath(record.target);
  } else {
    queueNodeMath(record.target);
  }
}

function scheduleMathLabel() {
  if (mathFlushQueued) return;
  mathFlushQueued = true;
  queueMicrotask(() => {
    mathFlushQueued = false;
    labelPendingMath();
  });
}

// 已处理容器（首个 svg 有 aria-label 或所有 svg 都是 presentation）直接跳过，
// 不再读取 assistive MathML 文本；MathJax 若把 role 重设回 img，上面的条件
// 会重新成立并触发补标。
function containerNeedsLabeling(container) {
  const svgs = container.querySelectorAll('svg');
  if (!svgs.length) return false;
  for (const svg of svgs) {
    if (svg.getAttribute('aria-label')) continue;
    if (svg.getAttribute('role') === 'presentation') continue;
    return true;
  }
  return false;
}

// 2026-12-30 审计 S-03：MathJax 的 \eqref 链接是 SVG <a>，只有字形 <use> 无文本，
// axe link-name 报 serious。根 <svg> 的 aria-label 不传递给内嵌 <a>，必须逐个命名。
function labelMathLinks(container) {
  for (const link of container.querySelectorAll('a[href^="#mjx-eqn"]')) {
    if (link.getAttribute('aria-label')) continue;
    if ((link.textContent || '').trim()) continue;
    const latex = link.getAttribute('data-latex') || '';
    const eqref = latex.match(/\\eqref\{([^}]*)\}/);
    let label;
    if (eqref) {
      label = `公式 (${eqref[1]})`;
    } else {
      const href = link.getAttribute('href') || '';
      const target = href.startsWith('#') ? decodeURIComponent(href.slice(1)) : href;
      label = `公式 ${target.replace(/^mjx-eqn:/, '')}`;
    }
    link.setAttribute('aria-label', label);
  }
}

function labelContainer(container) {
  if (!container.isConnected) return;
  labelMathLinks(container);
  if (!containerNeedsLabeling(container)) return;
  // 一个容器可能有多个 svg：MathJax 会给根 svg 加 role="img"，伸展型
  // 定界符等还会另生成带 role="img" 的 svg。只处理第一个会漏——实测
  // /demo/math/ 残留一条 svg[width="3.372ex"]。
  // 策略：第一个 svg 承担语义（用 MathML 的可访问名），其余一律降级为
  // 装饰。给每个 svg 复制同一句话会让读屏重复朗读同一个公式。
  const svgs = container.querySelectorAll('svg');
  const assistive = container.querySelector('mjx-assistive-mml math');
  let label = '';
  if (assistive) {
    label = (assistive.getAttribute('aria-label') || assistive.textContent || '').trim();
  }
  if (!label) {
    label = (container.getAttribute('aria-label') || container.textContent || '').trim();
  }
  svgs.forEach((svg, index) => {
    // aria-label 已就位 = 本函数处理过它；MathJax 之后重设 role 也不会
    // 撤掉 aria-label，所以"已命名"是稳定状态，跳过即可。
    if (svg.getAttribute('aria-label')) return;
    // 先比再写：值相同就不碰属性，避免给观察器制造无意义的唤醒。
    if (index === 0 && label) {
      if (svg.getAttribute('aria-label') !== label) {
        svg.setAttribute('role', 'img');
        svg.setAttribute('aria-label', label);
      }
    } else if (svg.getAttribute('role') !== 'presentation') {
      svg.setAttribute('role', 'presentation');
    }
  });
}

function labelPendingMath() {
  // 重入闸：本函数会改 role 与 aria-label，而观察器正盯着这两个属性。
  // 没有闸门时，找不到可访问名的分支持续 setAttribute 同一个值——按规范
  // 每次写属性都会排队一条 mutation record，于是回调再进来，形成无限微任务
  // 循环，页面主线程被饿死（实测 /demo/math/ 直接挂到超时，/demo/entry/ 正常）。
  if (labeling) return;
  labeling = true;
  try {
    const batch = Array.from(pendingMath);
    pendingMath.clear();
    for (const container of batch) labelContainer(container);
  } finally {
    labeling = false;
  }
}

function labelMathSvg() {
  for (const container of document.querySelectorAll('mjx-container')) pendingMath.add(container);
  labelPendingMath();
}
