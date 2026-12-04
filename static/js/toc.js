const links = Array.from(document.querySelectorAll('.sep-toc a[href^="#"]'));
if (links.length) {
  const byId = new Map();
  for (const link of links) {
    const id = decodeURIComponent(link.hash.slice(1));
    if (!byId.has(id)) byId.set(id, []);
    byId.get(id).push(link);
  }

  const headings = Array.from(
    document.querySelectorAll('.sep-entry-body h2[id], .sep-entry-body h3[id]')
  );

  let activeId = '';

  function setActive(id) {
    if (id === activeId) return;
    activeId = id;
    for (const link of links) link.classList.remove('is-active');
    const current = byId.get(id) || [];
    for (const link of current) link.classList.add('is-active');
    if (current.length && current[0].offsetParent) {
      current[0].scrollIntoView({ block: 'nearest' });
    }
  }

  function update() {
    if (!headings.length) return;
    let current = headings[0];
    for (const heading of headings) {
      if (heading.getBoundingClientRect().top <= 132) current = heading;
      else break;
    }
    setActive(current.id);
  }

  let ticking = false;
  window.addEventListener('scroll', () => {
    if (!ticking) {
      ticking = true;
      window.requestAnimationFrame(() => {
        update();
        ticking = false;
      });
    }
  }, { passive: true });

  update();
}
