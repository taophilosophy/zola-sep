// 图片缩放：medium-zoom 在正文图片上启用。`data-no-zoom` 的图片（链接图片、
// image 组件的 zoom=false）不接管；prefers-reduced-motion 命中时整体不启用，
// 避免前庭敏感用户被动画影响。

const zoomBody = document.querySelector('.sep-entry-body');
const zoomReduce = window.matchMedia('(prefers-reduced-motion: reduce)').matches;

if (zoomBody && !zoomReduce && typeof window.mediumZoom === 'function') {
  const zoomImages = [...zoomBody.querySelectorAll('img:not([data-no-zoom])')].filter(
    (img) => !img.closest('a'),
  );
  if (zoomImages.length > 0) {
    window.mediumZoom(zoomImages, {
      margin: 24,
      background: 'var(--sep-bg)',
      scrollOffset: 40,
    });
  }
}
