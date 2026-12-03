'use strict';

// All icons share a 24-unit grid so small menu items align on every platform.
const iconPaths = {
  toolbox: 'M3 9h18v11H3z M8 9V6h8v3 M3 13h18 M10 13v2h4v-2',
  phone: 'M8 2.5h8a2 2 0 0 1 2 2v15a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2v-15a2 2 0 0 1 2-2z M10 5h4 M11 18.5h2',
  ios: 'M7 2h10a2 2 0 0 1 2 2v16a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2z M10 4h4 M10 19h4',
  camera: 'M3 7h4l2-3h6l2 3h4v13H3z M8 13a4 4 0 1 0 8 0 4 4 0 0 0-8 0',
  computer: 'M3 4h18v13H3z M12 17v4 M8 21h8',
  devices: 'M5 4h14l3 11v5H2v-5z M2 15h20 M15 17.5h.1 M18.5 17.5h.1',
  scan: 'M4 8V4h4 M16 4h4v4 M4 16v4h4 M8 11a4 4 0 1 0 8 0 4 4 0 0 0-8 0 M15 14l5 6',
  capture: 'M5 4h12v13H5z M9 20h11V8',
  compare: 'M3 8h17l-4-4 M21 16H4l4 4',
  repair: 'M14 3a6 6 0 0 0-7 8L3 16a3 3 0 0 0 5 4l6-7a6 6 0 0 0 7-8l-4 4-3-1-1-2 3-3z',
  transfer: 'M3 6h6v13H3z M15 4h6v13h-6z M9 11h6 M12 8l3 3-3 3',
  service: 'M5 3h12v6 M5 3v18h9 M9 6h4 M10 18h1 M17 12a3 3 0 1 0 3 3 M20 12v3h-3',
  doctor: 'M3 4v5a4 4 0 0 0 8 0V4 M3 4h2 M9 4h2 M7 13v2a5 5 0 0 0 10 0v-3 M14 9a3 3 0 1 0 6 0 3 3 0 0 0-6 0',
  mirror: 'M3 4h18v12H3z M7 21l5-6 5 6z',
  chat: 'M4 4h16v12H9l-5 4z M8 8h8 M8 12h5',
  forensics: 'M5 12a7 7 0 0 1 14 0v3 M8 13v-1a4 4 0 0 1 8 0v3c0 3-1 5-2 7 M12 11v4c0 2-1 5-3 7 M5 15c0 2-1 3-2 4 M19 18l-1 3',
  security: 'M12 2l8 4v6c0 4-3 7-8 10-5-3-8-6-8-10V6z M8 12l3 3 5-6',
  logs: 'M5 3h14v18H5z M8 8h8 M8 12h8 M8 16h5',
  trash: 'M4 6h16 M9 6V3h6v3 M6 6l1 15h10l1-15 M10 9v8 M14 9v8',
  sanitize: 'M3 14L14 3l7 7-11 11H8z M8 9l7 7 M10 21h11',
  automation: 'M13 2L4 14h7l-1 8 10-14h-8z',
  settings: 'M3 6h7m5 0h6 M3 12h11m5 0h2 M3 18h3m5 0h10 M10 4v4h5V4z M14 10v4h5v-4z M6 16v4h5v-4z',
  photos: 'M3 4h18v16H3z M3 16l5-5 4 4 3-3 6 6 M14.5 8a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0',
  videos: 'M3 5h13v14H3z M16 10l5-3v10l-5-3',
  music: 'M9 17V6l11-3v12 M9 9l11-3 M3 18a3 2.5 0 1 0 6 0 3 2.5 0 1 0-6 0 M14 16a3 2.5 0 1 0 6 0 3 2.5 0 1 0-6 0',
  documents: 'M5 2h9l5 5v15H5z M14 2v6h5 M8 12h8 M8 16h6',
  downloads: 'M12 3v12 M7 10l5 5 5-5 M4 16v4h16v-4',
  upload: 'M12 16V4 M7 9l5-5 5 5 M4 17v3h16v-3',
  files: 'M3 6h6l2 2h10v12H3z',
  hidden: 'M3 3l18 18 M9.6 5.8a12 12 0 0 1 2.4-.3c5.5 0 9 6.5 9 6.5a19 19 0 0 1-3 3.8 M6.1 6.9C4.2 8.4 3 10.2 2 12c2.1 3.5 5.4 6.5 10 6.5a12 12 0 0 0 4.3-.9 M9.5 9.5a3.5 3.5 0 0 0 5 5',
  encrypted: 'M5 10h14v11H5z M8 10V7a4 4 0 0 1 8 0v3 M12 14v3',
  cache_remnants: 'M4 4h16v16H4z M4 15l5-5 4 4 2-2 5 5',
  thumbnails: 'M7 3h14v13H7z M3 7v13h14 M7 13l4-4 3 3 2-2 5 5',
  archive: 'M3 4h18v5H3z M5 9v12h14V9 M9 13h6',
  contacts: 'M5 3h15v18H5z M3 7h3 M3 12h3 M3 17h3 M10 9a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0 M9 17q3-6 7 0',
  call: 'M5 3l4 1 1 5-2 1q2 5 6 6l2-2 5 2-1 4c-1 4-17-3-17-15z',
  apps: 'M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z',
  calendar: 'M3 5h18v16H3z M3 10h18 M8 3v4 M16 3v4',
  forward: 'M3 12h17 M14 6l6 6-6 6',
  left: 'M15 5l-7 7 7 7',
  right: 'M9 5l7 7-7 7',
  select: 'M5 5h14v14H5z M9 12h6 M12 9v6',
};

function menuIcon(name) {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  svg.setAttribute('class', 'menu-icon');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('aria-hidden', 'true');
  svg.setAttribute('focusable', 'false');
  const path = document.createElementNS(ns, 'path');
  path.setAttribute('d', iconPaths[name]);
  svg.append(path);
  return svg;
}

for (const host of document.querySelectorAll('[data-icon]')) {
  host.replaceChildren(menuIcon(host.dataset.icon));
}
