// 无障碍补强：为正文宽表格补键盘焦点。
// CSS 在 <60rem 时把正文表格改为 display:block; overflow-x:auto；
// 加 tabindex 后键盘用户可以聚焦表格并用方向键横向滚动。
for (const table of document.querySelectorAll('.sep-entry-body table, .sep-section-block table')) {
  if (!table.hasAttribute('tabindex')) table.setAttribute('tabindex', '0');
}
