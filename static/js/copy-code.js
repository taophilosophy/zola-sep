// 代码块复制按钮：给正文中的每个 <pre> 追加按钮。文案由 base.html 的
// data-copy-code-label / data-copied-label 传入（i18n 词典的 copy_code_label
// 与 copied_label），主题不在这里写死语言。
// 复制走 clipboard API；非安全上下文回退到临时 textarea + execCommand。

const codeBody = document.querySelector('.sep-entry-body');
const codeRoot = document.documentElement;
const copyLabel = codeRoot.dataset.copyCodeLabel || 'Copy';
const copiedLabel = codeRoot.dataset.copiedLabel || 'Copied';

function writeClipboard(text) {
  if (navigator.clipboard && window.isSecureContext) {
    return navigator.clipboard.writeText(text);
  }
  return new Promise((resolve, reject) => {
    const area = document.createElement('textarea');
    area.value = text;
    area.setAttribute('readonly', '');
    area.style.position = 'fixed';
    area.style.opacity = '0';
    document.body.append(area);
    area.select();
    try {
      document.execCommand('copy') ? resolve() : reject(new Error('copy failed'));
    } catch (error) {
      reject(error);
    } finally {
      area.remove();
    }
  });
}

// 官方 `copy` 属性（Zola 0.21+，围栏写 `copy=false` 时渲染为 data-copy="false"）：
// 显式关闭复制按钮；缺省（无该属性或其它取值）照常加按钮。
function copyDisabled(el) {
  return Boolean(el && el.getAttribute('data-copy') === 'false');
}

if (codeBody) {
  for (const pre of codeBody.querySelectorAll('pre')) {
    const code = pre.querySelector('code') || pre;
    if (copyDisabled(pre) || copyDisabled(code)) continue;
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'sep-copy-code';
    button.textContent = copyLabel;
    button.setAttribute('aria-label', copyLabel);
    let timer = 0;
    button.addEventListener('click', () => {
      writeClipboard(code.textContent || '')
        .then(() => {
          button.textContent = copiedLabel;
          button.classList.add('is-copied');
          clearTimeout(timer);
          timer = setTimeout(() => {
            button.textContent = copyLabel;
            button.classList.remove('is-copied');
          }, 1600);
        })
        .catch(() => {
          /* 复制失败保持原状，不弹提示 */
        });
    });
    pre.append(button);
  }
}
