const root = document.documentElement;
const toggle = document.querySelector('[data-nav-toggle]');
const scrim = document.querySelector('.sep-sidebar-scrim');

function setNavOpen(open) {
  root.classList.toggle('sep-nav-open', open);
  if (toggle) toggle.setAttribute('aria-expanded', String(open));
  if (scrim) scrim.hidden = !open;
}

if (toggle) {
  toggle.addEventListener('click', () => {
    setNavOpen(!root.classList.contains('sep-nav-open'));
  });
}

if (scrim) {
  scrim.addEventListener('click', () => setNavOpen(false));
}

document.addEventListener('keydown', (event) => {
  if (event.key === 'Escape') setNavOpen(false);
});

document.querySelectorAll('.sep-sidebar a').forEach((link) => {
  link.addEventListener('click', () => {
    if (window.matchMedia('(max-width: 960px)').matches) setNavOpen(false);
  });
});

const desktop = window.matchMedia('(min-width: 961px)');
if (desktop.addEventListener) {
  desktop.addEventListener('change', (event) => {
    if (event.matches) setNavOpen(false);
  });
}

const active = document.querySelector('.sep-sidebar a.is-active');
if (active && desktop.matches) {
  active.scrollIntoView({ block: 'nearest' });
}
