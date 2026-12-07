// 无障碍补强：
// 1. 正文宽表格补键盘焦点；CSS 在 <60rem 时把表格改为 display:block; overflow-x:auto，
//    tabindex 让键盘用户可以聚焦表格并用方向键横向滚动。
// 2. 导航屏打开时把焦点限制在屏内；页面其余部分由 nav.js 设为 inert。
for (const table of document.querySelectorAll('.sep-entry-body table, .sep-section-block table')) {
  if (!table.hasAttribute('tabindex')) table.setAttribute('tabindex', '0');
}

const screen = document.getElementById('sep-nav-screen');
if (screen) {
  document.addEventListener('keydown', (event) => {
    if (event.key !== 'Tab' || screen.hidden) return;
    const items = Array.from(screen.querySelectorAll('a[href], button, summary'))
      .filter((element) => !element.disabled && element.offsetParent !== null);
    if (!items.length) return;
    const first = items[0];
    const last = items[items.length - 1];
    if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  });
}
