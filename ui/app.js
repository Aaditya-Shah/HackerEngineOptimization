/* HEO — HackerEngineOptimization UI
 * Vanilla ES2020, no build step, no dependencies. Works offline.
 *
 * Layout of this file:
 *   1. Core utilities (DOM builder, formatting, clipboard, downloads)
 *   2. Icons (hand-made inline SVG)
 *   3. API client + live events (SSE)
 *   4. Shared state (sites, providers caches) and theme
 *   5. UI components (cards, tables, tabs, dialogs, toasts, charts, findings…)
 *   6. Router, shell, command palette, keyboard shortcuts
 *   7. Pages (one section per sidebar page)
 *   8. Boot
 */
'use strict';
(() => {

/* =========================================================================
 * 1. Core utilities
 * ========================================================================= */

const PROPS = new Set(['value', 'checked', 'disabled', 'selected', 'multiple', 'readOnly', 'open', 'indeterminate', 'htmlFor', 'tabIndex', 'hidden', 'required', 'min', 'max', 'step']);

/** Build a DOM element. h('div', {class:'x', onclick: fn}, child, [children], 'text') */
function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  if (attrs != null && (typeof attrs !== 'object' || attrs instanceof Node || Array.isArray(attrs))) {
    kids.unshift(attrs);
    attrs = null;
  }
  if (attrs) setAttrs(el, attrs);
  append(el, kids);
  return el;
}

function setAttrs(el, attrs) {
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.setAttribute('class', v);
    else if (k === 'style' && typeof v === 'object') Object.assign(el.style, v);
    else if (k === 'dataset') Object.assign(el.dataset, v);
    else if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2).toLowerCase(), v);
    else if (PROPS.has(k)) el[k] = v;
    else el.setAttribute(k, v === true ? '' : String(v));
  }
}

function append(el, ...kids) {
  for (const kid of kids) {
    if (kid == null || kid === false || kid === true) continue;
    if (Array.isArray(kid)) append(el, ...kid);
    else if (kid instanceof Node) el.appendChild(kid);
    else el.appendChild(document.createTextNode(String(kid)));
  }
  return el;
}

const SVGNS = 'http://www.w3.org/2000/svg';
/** Build an SVG element. */
function s(tag, attrs, ...kids) {
  const el = document.createElementNS(SVGNS, tag);
  if (attrs) for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k.startsWith('on') && typeof v === 'function') el.addEventListener(k.slice(2).toLowerCase(), v);
    // CSS variables only resolve reliably as style properties, and inline style also beats stylesheet rules.
    else if ((k === 'fill' || k === 'stroke' || k === 'stop-color') && String(v).includes('var(')) el.style.setProperty(k, String(v));
    else el.setAttribute(k, String(v));
  }
  for (const kid of kids.flat()) {
    if (kid == null || kid === false) continue;
    el.appendChild(kid instanceof Node ? kid : document.createTextNode(String(kid)));
  }
  return el;
}

function clear(el) { while (el.firstChild) el.removeChild(el.firstChild); return el; }
function mount(el, ...kids) { clear(el); append(el, kids); return el; }
const $ = (sel, root = document) => root.querySelector(sel);
const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

function debounce(fn, ms) {
  let t;
  return (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
}

const NF = new Intl.NumberFormat();
const SEVERITIES = ['critical', 'high', 'medium', 'low', 'info'];
const SEV_COLORS = { critical: 'var(--sev-critical)', high: 'var(--sev-high)', medium: 'var(--sev-medium)', low: 'var(--sev-low)', info: 'var(--sev-info)' };

/** A "no data" marker with an explanation. Never show fake numbers. */
function na(tip = 'No data yet') {
  return h('span', { class: 'na', title: tip, 'aria-label': `Not available: ${tip}`, tabindex: '0' }, '—');
}

const fmt = {
  num(n, tip) { return n == null || Number.isNaN(n) ? na(tip) : NF.format(n); },
  /** Rates from the API are fractions 0..1; values above 1 are taken as already-percent. */
  pct(x, tip) {
    if (x == null || Number.isNaN(x)) return na(tip);
    const v = x <= 1 ? x * 100 : x;
    return `${v >= 10 || v === 0 ? Math.round(v) : v.toFixed(1)}%`;
  },
  pctNum(x) { if (x == null) return 0; return x <= 1 ? x * 100 : x; },
  ms(n) { if (n == null) return na('Not measured'); return n >= 1000 ? `${(n / 1000).toFixed(2)} s` : `${Math.round(n)} ms`; },
  bytes(n) {
    if (n == null) return na('Not measured');
    if (n < 1024) return `${n} B`;
    if (n < 1048576) return `${(n / 1024).toFixed(1)} KB`;
    return `${(n / 1048576).toFixed(1)} MB`;
  },
  date(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    if (Number.isNaN(d.getTime())) return String(iso);
    return d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
  },
  ago(iso) {
    if (!iso) return '';
    const d = new Date(iso);
    const t = d.getTime();
    if (Number.isNaN(t)) return String(iso);
    const diff = (Date.now() - t) / 1000;
    const future = diff < 0;
    const a = Math.abs(diff);
    let txt;
    if (a < 45) txt = 'just now';
    else if (a < 3600) txt = `${Math.round(a / 60)} min`;
    else if (a < 86400) txt = `${Math.round(a / 3600)} h`;
    else if (a < 86400 * 30) txt = `${Math.round(a / 86400)} d`;
    else return d.toLocaleDateString();
    if (txt === 'just now') return txt;
    return future ? `in ${txt}` : `${txt} ago`;
  },
  time(iso) {
    return iso ? h('time', { datetime: iso, title: fmt.date(iso) }, fmt.ago(iso)) : na('Not yet');
  },
  duration(a, b) {
    if (!a) return '';
    const ms = (b ? new Date(b) : new Date()) - new Date(a);
    if (!(ms >= 0)) return '';
    const sec = Math.round(ms / 1000);
    if (sec < 60) return `${sec}s`;
    if (sec < 3600) return `${Math.floor(sec / 60)}m ${sec % 60}s`;
    return `${Math.floor(sec / 3600)}h ${Math.floor((sec % 3600) / 60)}m`;
  },
  host(url) { try { return new URL(url).host; } catch { return url || ''; } },
  plural(n, one, many) { return `${NF.format(n)} ${n === 1 ? one : (many || one + 's')}`; },
};

async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const ta = h('textarea', { style: { position: 'fixed', opacity: '0' } });
    ta.value = text;
    document.body.appendChild(ta);
    ta.select();
    try { document.execCommand('copy'); } finally { ta.remove(); }
  }
  toast('Copied to clipboard', { type: 'success', timeout: 1800 });
}

function saveBlob(blob, filename) {
  const url = URL.createObjectURL(blob);
  const a = h('a', { href: url, download: filename, style: { display: 'none' } });
  document.body.appendChild(a);
  a.click();
  setTimeout(() => { URL.revokeObjectURL(url); a.remove(); }, 1000);
}

function saveText(text, filename, type = 'text/plain') {
  saveBlob(new Blob([text], { type: `${type};charset=utf-8` }), filename);
  toast(`Saved ${filename}`, { type: 'success', timeout: 2000 });
}

function validUrl(v) {
  try { const u = new URL(v); return u.protocol === 'http:' || u.protocol === 'https:'; } catch { return false; }
}
/** Accept "example.com" and turn it into "https://example.com". */
function normalizeUrl(v) {
  v = (v || '').trim();
  if (!v) return '';
  if (!/^[a-z][a-z0-9+.-]*:\/\//i.test(v)) v = `https://${v}`;
  return v;
}

/* =========================================================================
 * 2. Icons — hand-made, 24px grid, 1.75 stroke
 * ========================================================================= */

const ICONS = {
  users: '<circle cx="9" cy="8.5" r="3.25"/><path d="M3.5 19c.6-3.2 2.8-5 5.5-5s4.9 1.8 5.5 5"/><circle cx="16.5" cy="9.5" r="2.5"/><path d="M15.5 14.2c2.6-.3 4.5 1.3 5 4.3"/>',
  lock: '<rect x="5" y="10.5" width="14" height="10" rx="2.5"/><path d="M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3"/>',
  pin: '<path d="M12 21s-6.5-6.2-6.5-11a6.5 6.5 0 0 1 13 0c0 4.8-6.5 11-6.5 11z"/><circle cx="12" cy="10" r="2.25"/>',
  overview: '<rect x="3.5" y="3.5" width="7" height="7" rx="2"/><rect x="13.5" y="3.5" width="7" height="4.5" rx="2"/><rect x="13.5" y="11" width="7" height="9.5" rx="2"/><rect x="3.5" y="13.5" width="7" height="7" rx="2"/>',
  sites: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.6 2.4 3.8 5.2 3.8 8.5s-1.2 6.1-3.8 8.5c-2.6-2.4-3.8-5.2-3.8-8.5S9.4 5.9 12 3.5z"/>',
  crawl: '<circle cx="12" cy="12" r="2.5"/><circle cx="5" cy="5.5" r="1.75"/><circle cx="19" cy="5.5" r="1.75"/><circle cx="5" cy="18.5" r="1.75"/><circle cx="19" cy="18.5" r="1.75"/><path d="M6.4 6.9l3.8 3.4M17.6 6.9l-3.8 3.4M6.4 17.1l3.8-3.4M17.6 17.1l-3.8-3.4"/>',
  analyze: '<path d="M14 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h4"/><path d="M14 3.5l4 4V10"/><circle cx="16" cy="16" r="3"/><path d="M18.2 18.2l2.3 2.3"/><path d="M8.5 9h4M8.5 12.5h2.5"/>',
  aeo: '<path d="M20 12.5c0 4-3.6 7-8 7-1.2 0-2.3-.2-3.3-.6L4 20l1.2-3.6C4.4 15.2 4 13.9 4 12.5c0-4 3.6-7 8-7s8 3 8 7z"/><path d="M10.2 10.4a1.9 1.9 0 1 1 2.6 1.8c-.5.2-.8.6-.8 1.1v.4"/><path d="M12 15.6v.1"/>',
  geo: '<path d="M12 3.5l1.9 5.1 5.1 1.9-5.1 1.9L12 17.5l-1.9-5.1L5 10.5l5.1-1.9z"/><path d="M18.5 16l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8z"/>',
  visibility: '<path d="M2.8 12S6.2 5.5 12 5.5 21.2 12 21.2 12 17.8 18.5 12 18.5 2.8 12 2.8 12z"/><circle cx="12" cy="12" r="3"/>',
  llms: '<rect x="5" y="7.5" width="14" height="11" rx="3"/><path d="M12 4v3.5"/><circle cx="12" cy="3.5" r="1"/><circle cx="9.5" cy="12.5" r="1.1"/><circle cx="14.5" cy="12.5" r="1.1"/><path d="M9.5 15.8h5M2.8 11.5v3M21.2 11.5v3"/>',
  schema: '<path d="M8.5 4C6.5 4 6 5 6 6.5v2.8c0 1.2-.8 2.2-2 2.7 1.2.5 2 1.5 2 2.7v2.8C6 19 6.5 20 8.5 20"/><path d="M15.5 4c2 0 2.5 1 2.5 2.5v2.8c0 1.2.8 2.2 2 2.7-1.2.5-2 1.5-2 2.7v2.8c0 1.5-.5 2.5-2.5 2.5"/>',
  keywords: '<path d="M4 7.5V4.8c0-.4.4-.8.8-.8h6.4c.5 0 .9.2 1.2.5l7.6 7.6c.6.6.6 1.6 0 2.2l-5.5 5.5c-.6.6-1.6.6-2.2 0L4.7 12.2c-.4-.3-.7-.8-.7-1.3V7.5z"/><circle cx="8.3" cy="8.3" r="1.4"/>',
  providers: '<rect x="6" y="6" width="12" height="12" rx="2.5"/><rect x="9.5" y="9.5" width="5" height="5" rx="1"/><path d="M9.5 3v3M14.5 3v3M9.5 18v3M14.5 18v3M3 9.5h3M3 14.5h3M18 9.5h3M18 14.5h3"/>',
  mcp: '<circle cx="12" cy="12" r="2.6"/><circle cx="12" cy="4.5" r="1.6"/><circle cx="18.5" cy="16" r="1.6"/><circle cx="5.5" cy="16" r="1.6"/><path d="M12 6.1v3.3M17.1 15.2l-2.9-1.7M6.9 15.2l2.9-1.7"/>',
  automations: '<path d="M20 12a8 8 0 1 1-2.3-5.6"/><path d="M20 4.5v4h-4"/><path d="M12 8v4.2l2.8 1.8"/>',
  settings: '<circle cx="12" cy="12" r="3"/><path d="M19.4 14.6l1.3 1-1.8 3.1-1.6-.6a7.4 7.4 0 0 1-2.2 1.3L14.8 21h-3.6l-.3-1.6a7.4 7.4 0 0 1-2.2-1.3l-1.6.6-1.8-3.1 1.3-1a7.6 7.6 0 0 1 0-2.6l-1.3-1 1.8-3.1 1.6.6a7.4 7.4 0 0 1 2.2-1.3l.3-1.6h3.6l.3 1.6a7.4 7.4 0 0 1 2.2 1.3l1.6-.6 1.8 3.1-1.3 1a7.6 7.6 0 0 1 0 2.6z"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  trash: '<path d="M4.5 7h15M9.5 7V5.2c0-.4.3-.7.7-.7h3.6c.4 0 .7.3.7.7V7M6.5 7l.8 11.6c.1 1 .9 1.9 2 1.9h5.4c1.1 0 1.9-.9 2-1.9L17.5 7"/><path d="M10 10.5v6M14 10.5v6"/>',
  edit: '<path d="M4 20h4.2L19 9.2a2.1 2.1 0 0 0 0-3L17.8 5a2.1 2.1 0 0 0-3 0L4 15.8V20z"/><path d="M13.5 6.5l4 4"/>',
  play: '<path d="M7.5 5.2v13.6c0 .6.7 1 1.2.7l10.6-6.8c.5-.3.5-1 0-1.4L8.7 4.5c-.5-.3-1.2.1-1.2.7z"/>',
  stop: '<rect x="6" y="6" width="12" height="12" rx="2.5"/>',
  refresh: '<path d="M19.5 12a7.5 7.5 0 0 1-13.2 4.9M4.5 12a7.5 7.5 0 0 1 13.2-4.9"/><path d="M18 3.5v3.8h-3.8M6 20.5v-3.8h3.8"/>',
  download: '<path d="M12 4v11M7.5 10.5L12 15l4.5-4.5"/><path d="M4.5 16.5v1.5a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-1.5"/>',
  upload: '<path d="M12 15V4M7.5 8.5L12 4l4.5 4.5"/><path d="M4.5 16.5v1.5a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-1.5"/>',
  copy: '<rect x="8.5" y="8.5" width="11" height="11" rx="2.2"/><path d="M15.5 8.5V6.2c0-1-.8-1.7-1.7-1.7H6.2c-1 0-1.7.8-1.7 1.7v7.6c0 1 .8 1.7 1.7 1.7h2.3"/>',
  check: '<path d="M5 12.5l4.5 4.5L19 7.5"/>',
  x: '<path d="M6.5 6.5l11 11M17.5 6.5l-11 11"/>',
  chevron: '<path d="M9.5 6l6 6-6 6"/>',
  chevronDown: '<path d="M6 9.5l6 6 6-6"/>',
  arrowUp: '<path d="M12 18.5V6M7 10.5l5-5 5 5"/>',
  arrowRight: '<path d="M5 12h13.5M13.5 7l5 5-5 5"/>',
  search: '<circle cx="10.5" cy="10.5" r="6"/><path d="M15 15l4.5 4.5"/>',
  sun: '<circle cx="12" cy="12" r="3.8"/><path d="M12 2.8v2M12 19.2v2M2.8 12h2M19.2 12h2M5.5 5.5l1.4 1.4M17.1 17.1l1.4 1.4M5.5 18.5l1.4-1.4M17.1 6.9l1.4-1.4"/>',
  moon: '<path d="M19.5 14.6A7.8 7.8 0 0 1 9.4 4.5a7.8 7.8 0 1 0 10.1 10.1z"/>',
  menu: '<path d="M4 7h16M4 12h16M4 17h16"/>',
  external: '<path d="M14 4.5h5.5V10M19.5 4.5L11 13"/><path d="M17.5 14v3.5a2 2 0 0 1-2 2h-9a2 2 0 0 1-2-2v-9a2 2 0 0 1 2-2H10"/>',
  alert: '<path d="M10.3 4.6L3 17.3c-.8 1.3.2 2.9 1.7 2.9h14.6c1.5 0 2.5-1.6 1.7-2.9L13.7 4.6c-.8-1.3-2.6-1.3-3.4 0z"/><path d="M12 9.5v4M12 16.8v.1"/>',
  info: '<circle cx="12" cy="12" r="8.5"/><path d="M12 11v5M12 7.8v.1"/>',
  checkCircle: '<circle cx="12" cy="12" r="8.5"/><path d="M8.2 12.3l2.6 2.6 5-5.2"/>',
  xCircle: '<circle cx="12" cy="12" r="8.5"/><path d="M9.2 9.2l5.6 5.6M14.8 9.2l-5.6 5.6"/>',
  file: '<path d="M13.5 3.5H7a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9z"/><path d="M13.5 3.5V9H19"/><path d="M8.5 13h7M8.5 16.5h5"/>',
  link: '<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>',
  zap: '<path d="M13 3L5 13.5h6L10.5 21 19 10.5h-6L13 3z"/>',
  flask: '<path d="M9.5 3.5h5M10.5 3.5v5.3L5 18.2c-.7 1.2.2 2.3 1.5 2.3h11c1.3 0 2.2-1.1 1.5-2.3l-5.5-9.4V3.5"/><path d="M7.8 14h8.4"/>',
  terminal: '<rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="M7 9.5l3 2.5-3 2.5M12.5 15h4.5"/>',
  list: '<path d="M9 6.5h11M9 12h11M9 17.5h11"/><circle cx="4.8" cy="6.5" r="1"/><circle cx="4.8" cy="12" r="1"/><circle cx="4.8" cy="17.5" r="1"/>',
  layers: '<path d="M12 3.5l8.5 4.5L12 12.5 3.5 8 12 3.5z"/><path d="M3.5 12L12 16.5 20.5 12M3.5 16L12 20.5 20.5 16"/>',
  command: '<path d="M9 9V6.5A2.5 2.5 0 1 0 6.5 9H9zm0 0v6m0-6h6m-6 6H6.5A2.5 2.5 0 1 0 9 17.5V15zm0 0h6m0 0v2.5a2.5 2.5 0 1 0 2.5-2.5H15zm0 0V9m0 0V6.5A2.5 2.5 0 1 1 17.5 9H15z"/>',
  key: '<circle cx="8" cy="15" r="4"/><path d="M11 12.2L19.5 3.8M16.5 6.8l2.5 2.5M14.5 8.8l2 2"/>',
  pages: '<rect x="5" y="3.5" width="12" height="15" rx="2"/><path d="M8 21h9.5a2 2 0 0 0 2-2V7"/><path d="M8 8h6M8 11.5h6M8 15h3.5"/>',
  activity: '<path d="M3.5 12h4l2.5-6.5 4 13 2.5-6.5h4"/>',
  shield: '<path d="M12 3.5l7 2.8v5.4c0 4.4-3 7.9-7 8.8-4-.9-7-4.4-7-8.8V6.3l7-2.8z"/><path d="M9 12l2.2 2.2L15.5 10"/>',
  mail: '<rect x="3.5" y="5.5" width="17" height="13" rx="2.5"/><path d="M4.5 7l7.5 6 7.5-6"/>',
  github: '<path d="M9 19c-4 1.3-4-2-5.5-2.5M14.5 21v-3.2c0-.9.1-1.6-.5-2.2 2.8-.3 5.5-1.4 5.5-6 0-1.2-.4-2.3-1.2-3.2.1-.3.5-1.6-.1-3.2 0 0-1-.3-3.3 1.2a11.4 11.4 0 0 0-6 0C6.6 2.9 5.6 3.2 5.6 3.2 5 4.8 5.4 6.1 5.5 6.4c-.8.9-1.2 2-1.2 3.2 0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.3-.5 2.2V21"/>',
  linkedin: '<rect x="3.5" y="3.5" width="17" height="17" rx="3"/><path d="M8 10.5V16.5M8 7.6v.1M11.5 16.5v-6M11.5 13c0-1.6 1-2.6 2.4-2.6s2.1 1 2.1 2.6v3.5"/>',
  folder: '<path d="M3.5 7.5c0-1.1.9-2 2-2h4l2 2h7c1.1 0 2 .9 2 2v8c0 1.1-.9 2-2 2h-13c-1.1 0-2-.9-2-2v-10z"/>',
  sparkle: '<path d="M12 4l1.6 4.4L18 10l-4.4 1.6L12 16l-1.6-4.4L6 10l4.4-1.6z"/>',
};

function icon(name, size = 16, label) {
  const el = document.createElementNS(SVGNS, 'svg');
  el.setAttribute('viewBox', '0 0 24 24');
  el.setAttribute('width', size);
  el.setAttribute('height', size);
  el.setAttribute('fill', 'none');
  el.setAttribute('stroke', 'currentColor');
  el.setAttribute('stroke-width', '1.75');
  el.setAttribute('stroke-linecap', 'round');
  el.setAttribute('stroke-linejoin', 'round');
  if (label) { el.setAttribute('role', 'img'); el.setAttribute('aria-label', label); }
  else el.setAttribute('aria-hidden', 'true');
  el.innerHTML = ICONS[name] || ICONS.info; // static, trusted strings only
  return el;
}

/* =========================================================================
 * 3. API client + live events
 * ========================================================================= */

const TOKEN_PLACEHOLDER = '__HEO_' + 'TOKEN__';
function getToken() {
  const t = window.HEO_TOKEN;
  if (t && t !== TOKEN_PLACEHOLDER) return t;
  try { return sessionStorage.getItem('heo-token') || ''; } catch { return ''; }
}

class ApiError extends Error {
  constructor(message, status) { super(message); this.status = status; }
}

async function api(method, path, body) {
  const headers = { Authorization: `Bearer ${getToken()}`, Accept: 'application/json' };
  const opts = { method, headers };
  if (body !== undefined) {
    headers['Content-Type'] = 'application/json';
    opts.body = JSON.stringify(body);
  }
  let res;
  try {
    res = await fetch(`/api${path}`, opts);
  } catch {
    throw new ApiError('Cannot reach the HEO server. Is it still running?', 0);
  }
  const text = await res.text();
  let data = null;
  if (text) { try { data = JSON.parse(text); } catch { data = text; } }
  if (!res.ok) {
    const msg = (data && typeof data === 'object' && data.error) || (typeof data === 'string' && data.length < 300 && data) || `${res.status} ${res.statusText}`;
    if (res.status === 401) { const t = getToken(); if (!t || t.startsWith('heou_')) { try { sessionStorage.removeItem('heo-token'); } catch { /* ignore */ } maybeShowLogin('The server rejected the API token.'); } else showTokenBanner('The server rejected the API token.'); }
    throw new ApiError(msg, res.status);
  }
  return data;
}
const GET = (p) => api('GET', p);
const POST = (p, b = {}) => api('POST', p, b);
const PUT = (p, b = {}) => api('PUT', p, b);
const DEL = (p) => api('DELETE', p);
const qs = (o) => {
  const p = new URLSearchParams();
  for (const [k, v] of Object.entries(o)) if (v != null && v !== '') p.set(k, v);
  const str = p.toString();
  return str ? `?${str}` : '';
};

/** Download a file from an authenticated endpoint and save it. */
async function downloadFile(path, fallbackName) {
  let res;
  try {
    res = await fetch(`/api${path}`, { headers: { Authorization: `Bearer ${getToken()}` } });
  } catch {
    throw new ApiError('Cannot reach the HEO server.', 0);
  }
  if (!res.ok) {
    let msg = `${res.status} ${res.statusText}`;
    try { const j = await res.json(); if (j && j.error) msg = j.error; } catch { /* not JSON */ }
    throw new ApiError(msg, res.status);
  }
  const cd = res.headers.get('Content-Disposition') || '';
  let name = fallbackName;
  const star = /filename\*\s*=\s*(?:UTF-8'')?([^;]+)/i.exec(cd);
  const plain = /filename\s*=\s*"?([^";]+)"?/i.exec(cd);
  try {
    if (star) name = decodeURIComponent(star[1].trim().replace(/^"|"$/g, ''));
    else if (plain) name = plain[1].trim();
  } catch { /* keep fallback */ }
  name = name.replace(/[\\/:*?"<>|]+/g, '_');
  saveBlob(await res.blob(), name);
  toast(`Downloaded ${name}`, { type: 'success', timeout: 2200 });
}

/** One EventSource for the whole app; pages subscribe through ctx.on(). */
const bus = {
  handlers: new Map(),
  es: null,
  connect() {
    if (this.es) this.es.close();
    const token = getToken();
    if (!token) { setConn('down', 'No token'); return; }
    let es;
    try { es = new EventSource(`/api/events?token=${encodeURIComponent(token)}`); }
    catch { setConn('down', 'Live updates off'); return; }
    this.es = es;
    es.onopen = () => setConn('live', 'Live');
    es.onerror = () => setConn(es.readyState === 2 ? 'down' : 'connecting', es.readyState === 2 ? 'Offline' : 'Reconnecting…');
    es.onmessage = (e) => {
      let d;
      try { d = JSON.parse(e.data); } catch { return; }
      if (!d || !d.kind) return;
      this.emit(d.kind, d);
      this.emit('*', d);
    };
  },
  on(kind, fn) {
    if (!this.handlers.has(kind)) this.handlers.set(kind, new Set());
    this.handlers.get(kind).add(fn);
    return () => this.handlers.get(kind).delete(fn);
  },
  emit(kind, d) {
    const set = this.handlers.get(kind);
    if (set) for (const fn of Array.from(set)) { try { fn(d); } catch (err) { console.error(err); } }
  },
};

function setConn(state, label) {
  const el = $('#conn');
  if (!el) return;
  el.dataset.state = state;
  $('.conn-label', el).textContent = label;
  el.title = state === 'live' ? 'Receiving live progress from the HEO server' : 'Live progress is not connected; pages still work and refresh on demand';
}

/* =========================================================================
 * 4. Shared state + theme
 * ========================================================================= */

const store = {
  sites: null,
  providers: null,
  async getSites(force = false) {
    if (!this.sites || force) this.sites = await GET('/sites');
    return this.sites;
  },
  async getProviders(force = false) {
    if (!this.providers || force) this.providers = await GET('/providers');
    return this.providers;
  },
  siteById(id) { return (this.sites || []).find((x) => x.id === Number(id)); },
  siteLabel(id) {
    const st = this.siteById(id);
    return st ? (st.name || st.host || st.url) : `Site #${id}`;
  },
  lastSite() { try { return Number(localStorage.getItem('heo-last-site')) || null; } catch { return null; } },
  setLastSite(id) { try { localStorage.setItem('heo-last-site', String(id)); } catch { /* ignore */ } },
};

const theme = {
  pref() { try { return localStorage.getItem('heo-theme') || 'system'; } catch { return 'system'; } },
  resolved() {
    const p = this.pref();
    if (p === 'light' || p === 'dark') return p;
    return window.matchMedia && matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  },
  set(p) {
    try { localStorage.setItem('heo-theme', p); } catch { /* ignore */ }
    this.apply();
  },
  apply() {
    document.documentElement.setAttribute('data-theme', this.resolved());
    const btn = $('#themeBtn');
    if (btn) {
      const dark = this.resolved() === 'dark';
      mount(btn, icon(dark ? 'sun' : 'moon', 18));
      btn.setAttribute('aria-label', dark ? 'Switch to light theme' : 'Switch to dark theme');
      btn.title = dark ? 'Light theme' : 'Dark theme';
    }
    document.dispatchEvent(new CustomEvent('heo-theme'));
  },
  toggle() { this.set(this.resolved() === 'dark' ? 'light' : 'dark'); },
};

/* =========================================================================
 * 5. UI components
 * ========================================================================= */

/* ---- Toasts ---- */
function toast(message, { type = 'info', title, timeout = 4200, action } = {}) {
  const host = $('#toasts');
  const ic = { success: 'checkCircle', error: 'xCircle', info: 'info' }[type] || 'info';
  const el = h('div', { class: `toast ${type}`, role: type === 'error' ? 'alert' : 'status' },
    h('span', { class: 't-icon' }, icon(ic, 18)),
    h('div', { class: 't-body' },
      title ? h('div', { class: 't-title' }, title) : null,
      h('div', { class: title ? 't-msg' : '' }, message),
      action ? h('div', { class: 't-actions' }, h('button', { class: 'btn xs', type: 'button', onclick: () => { action.run(); close(); } }, action.label)) : null),
    h('button', { class: 'icon-btn', type: 'button', 'aria-label': 'Dismiss notification', style: { width: '24px', height: '24px' }, onclick: () => close() }, icon('x', 14)));
  let closed = false;
  function close() {
    if (closed) return;
    closed = true;
    el.classList.add('leaving');
    setTimeout(() => el.remove(), 170);
  }
  host.appendChild(el);
  while (host.children.length > 5) host.firstChild.remove();
  if (timeout) setTimeout(close, type === 'error' ? Math.max(timeout, 7000) : timeout);
  return close;
}
const toastError = (err, title = 'Something went wrong') => toast(err && err.message ? err.message : String(err), { type: 'error', title });

/* ---- Basic building blocks ---- */
function pageHead(title, sub, actions) {
  return h('div', { class: 'page-head' },
    h('div', null, h('h1', { tabindex: '-1', class: 'page-title' }, title), sub ? h('p', { class: 'sub' }, sub) : null),
    actions ? h('div', { class: 'actions' }, actions) : null);
}

function card({ title, sub, actions, body, foot, cls = '', flush = false, id } = {}) {
  return h('section', { class: `card ${cls}`, id, 'aria-label': typeof title === 'string' ? title : null },
    title || actions ? h('div', { class: 'card-head' },
      h('div', null, h('h2', null, title), sub ? h('div', { class: 'card-sub' }, sub) : null),
      actions ? h('div', { class: 'row' }, actions) : null) : null,
    h('div', { class: flush ? 'card-body flush' : 'card-body' }, body),
    foot ? h('div', { class: 'card-foot' }, foot) : null);
}

function btn(label, { onClick, kind = '', iconName, size = '', title, type = 'button', ariaLabel, disabled, href } = {}) {
  const cls = ['btn', kind, size, !label && iconName ? 'icon' : ''].filter(Boolean).join(' ');
  const kids = [iconName ? icon(iconName, size === 'xs' ? 13 : 15) : null, label ? h('span', null, label) : null];
  if (href) return h('a', { class: cls, href, title, 'aria-label': ariaLabel || (!label ? title : null), style: { textDecoration: 'none' } }, kids);
  const b = h('button', { class: cls, type, title, 'aria-label': ariaLabel || (!label ? title : null), disabled }, kids);
  if (onClick) b.addEventListener('click', (e) => runBusy(b, () => onClick(e)));
  return b;
}

/** Run an async action while showing a spinner on the button. */
async function runBusy(button, fn) {
  if (button.classList.contains('loading')) return;
  const result = fn();
  if (!result || typeof result.then !== 'function') return;
  const first = button.firstChild;
  const sp = h('span', { class: 'spinner', 'aria-hidden': 'true', style: { width: '13px', height: '13px' } });
  button.classList.add('loading');
  button.setAttribute('aria-busy', 'true');
  if (first && first.nodeName.toLowerCase() === 'svg') first.replaceWith(sp); else button.prepend(sp);
  try { await result; } catch (err) { toastError(err); } finally {
    button.classList.remove('loading');
    button.removeAttribute('aria-busy');
    if (first && first.nodeName.toLowerCase() === 'svg' && sp.isConnected) sp.replaceWith(first); else sp.remove();
  }
}

function badge(text, cls = '', title) { return h('span', { class: `badge ${cls}`, title }, text); }
function sevBadge(sev) { return h('span', { class: `badge sev-${sev}` }, h('span', { class: 'bdot' }), sev); }
function statusBadge(status) {
  const map = { done: 'ok', finished: 'ok', success: 'ok', ok: 'ok', running: 'accent pulse', queued: 'outline', paused: 'warn', pausing: 'warn', cancelled: 'warn', failed: 'bad', error: 'bad' };
  const cls = map[status] || '';
  return h('span', { class: `badge ${cls}` }, (status === 'running' || status === 'queued') ? h('span', { class: 'bdot' }) : null, status || 'unknown');
}
function boolBadge(v, yes = 'Yes', no = 'No') { return v ? badge(yes, 'ok') : badge(no, 'bad'); }

function field(label, input, { hint, required, id } = {}) {
  const fid = id || input.id || `f-${Math.random().toString(36).slice(2, 9)}`;
  if (!input.id && (input.tagName === 'INPUT' || input.tagName === 'SELECT' || input.tagName === 'TEXTAREA')) input.id = fid;
  const labelEl = (input.tagName === 'INPUT' || input.tagName === 'SELECT' || input.tagName === 'TEXTAREA')
    ? h('label', { for: input.id }, label, required ? h('span', { class: 'req', 'aria-hidden': 'true' }, '*') : null)
    : h('span', { class: 'label', id: `${fid}-l` }, label);
  if (!(input.tagName === 'INPUT' || input.tagName === 'SELECT' || input.tagName === 'TEXTAREA')) input.setAttribute('aria-labelledby', `${fid}-l`);
  return h('div', { class: 'field' }, labelEl, input, hint ? h('div', { class: 'hint' }, hint) : null);
}

function input(attrs = {}) { return h('input', { class: 'input', type: 'text', autocomplete: 'off', spellcheck: 'false', ...attrs }); }
function textarea(attrs = {}) { return h('textarea', { class: 'input', spellcheck: 'false', ...attrs }); }
function select(options, value, attrs = {}) {
  const el = h('select', { class: 'input', ...attrs });
  for (const o of options) {
    const opt = typeof o === 'object' ? o : { value: o, label: o };
    el.appendChild(h('option', { value: String(opt.value), selected: String(opt.value) === String(value) }, opt.label));
  }
  return el;
}
function switchEl(label, checked, attrs = {}) {
  const inp = h('input', { type: 'checkbox', role: 'switch', checked: !!checked, ...attrs });
  const wrap = h('label', { class: 'switch' }, inp, h('span', { class: 'track', 'aria-hidden': 'true' }), label ? h('span', null, label) : null);
  wrap.input = inp;
  return wrap;
}
function checkbox(label, checked, attrs = {}) {
  const inp = h('input', { type: 'checkbox', checked: !!checked, ...attrs });
  const wrap = h('label', { class: 'check' }, inp, h('span', null, label));
  wrap.input = inp;
  return wrap;
}

/** Chips input: Enter or comma adds, Backspace removes the last chip. */
function chipsInput(values = [], { placeholder = 'Type and press Enter', label = 'items' } = {}) {
  const items = [...values];
  const inp = h('input', { type: 'text', placeholder, 'aria-label': `Add ${label}`, autocomplete: 'off' });
  const wrap = h('div', { class: 'chips', onclick: (e) => { if (e.target === wrap) inp.focus(); } });
  function render() {
    $$('.chip', wrap).forEach((c) => c.remove());
    items.forEach((v, i) => {
      wrap.insertBefore(h('span', { class: 'chip' }, v,
        h('button', { type: 'button', 'aria-label': `Remove ${v}`, onclick: () => { items.splice(i, 1); render(); inp.focus(); } }, icon('x', 11))), inp);
    });
  }
  function commit() {
    const parts = inp.value.split(',').map((x) => x.trim()).filter(Boolean);
    for (const p of parts) if (!items.includes(p)) items.push(p);
    inp.value = '';
    render();
  }
  inp.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ',') { e.preventDefault(); commit(); }
    else if (e.key === 'Backspace' && !inp.value && items.length) { items.pop(); render(); }
  });
  inp.addEventListener('blur', commit);
  inp.addEventListener('paste', () => setTimeout(commit, 0));
  wrap.appendChild(inp);
  render();
  wrap.getValues = () => { commit(); return [...items]; };
  wrap.input = inp;
  return wrap;
}

function chipList(values, cls = '') {
  if (!values || !values.length) return h('span', { class: 'faint' }, 'None');
  return h('div', { class: 'chip-list' }, values.map((v) => h('span', { class: `chip static ${cls}` }, v)));
}

/* ---- Loading, empty and error states ---- */
function loading(lines = 3) {
  return h('div', { class: 'loading-wrap', 'aria-busy': 'true', 'aria-label': 'Loading' },
    Array.from({ length: lines }, (_, i) => h('div', { class: 'skeleton sk-line', style: { width: `${90 - i * 15}%` } })));
}
function loadingBlocks(n = 4) {
  return h('div', { class: 'grid g-4', 'aria-busy': 'true', 'aria-label': 'Loading' }, Array.from({ length: n }, () => h('div', { class: 'skeleton sk-block' })));
}
function empty({ iconName = 'info', title, text, action, compact } = {}) {
  return h('div', { class: `empty${compact ? ' compact' : ''}` },
    h('div', { class: 'empty-icon' }, icon(iconName, 22)),
    title ? h('h3', null, title) : null,
    text ? h('p', null, text) : null,
    action || null);
}
function errorBox(err, retry) {
  return h('div', { class: 'alert error', role: 'alert' }, icon('alert', 18),
    h('div', { class: 'alert-body' },
      h('div', { class: 'alert-title' }, 'Could not load this'),
      h('div', null, err && err.message ? err.message : String(err))),
    retry ? btn('Retry', { size: 'sm', iconName: 'refresh', onClick: retry }) : null);
}
function alertBox(kind, title, text, extra) {
  return h('div', { class: `alert ${kind}`, role: kind === 'error' ? 'alert' : 'note' }, icon(kind === 'info' ? 'info' : 'alert', 18),
    h('div', { class: 'alert-body' }, title ? h('div', { class: 'alert-title' }, title) : null, text ? h('div', null, text) : null, extra || null));
}

/** Render an async section: shows skeleton, then result or error with retry. */
async function asyncSection(el, loader, render, { skeleton } = {}) {
  const run = async () => {
    mount(el, skeleton ? skeleton() : loading());
    try {
      const data = await loader();
      mount(el, render(data, run));
    } catch (err) {
      mount(el, errorBox(err, run));
    }
  };
  await run();
  return run;
}

/* ---- Code block with copy ---- */
function codeBlock(text, { label = 'Code', filename, wrap = false, maxHeight } = {}) {
  if (text != null && typeof text === 'object') text = JSON.stringify(text, null, 2);
  text = text == null ? '' : String(text);
  const pre = h('pre', { class: wrap ? 'wrap' : '', tabindex: '0', style: maxHeight ? { maxHeight } : null }, h('code', null, text));
  return h('div', { class: 'code' },
    h('div', { class: 'code-head' }, h('span', null, label),
      h('div', { class: 'row' },
        filename ? btn('Download', { size: 'xs', kind: 'ghost', iconName: 'download', onClick: () => saveText(text, filename) }) : null,
        btn('Copy', { size: 'xs', kind: 'ghost', iconName: 'copy', onClick: () => copyText(text) }))),
    pre);
}
const pretty = (o) => { try { return JSON.stringify(o, null, 2); } catch { return String(o); } };

/* ---- Dialogs ---- */
function modal({ title, body, actions = [], wide = false, onClose } = {}) {
  const dlg = h('dialog', { class: `modal${wide ? ' wide' : ''}`, 'aria-label': title });
  const close = () => { if (dlg.open) dlg.close(); };
  append(dlg, [
    h('div', { class: 'modal-head' }, h('h2', null, title),
      h('button', { class: 'icon-btn', type: 'button', 'aria-label': 'Close dialog', onclick: close }, icon('x', 16))),
    h('div', { class: 'modal-body' }, body),
    actions.length ? h('div', { class: 'modal-foot' }, actions) : null,
  ]);
  dlg.addEventListener('close', () => { dlg.remove(); if (onClose) onClose(); });
  dlg.addEventListener('click', (e) => { if (e.target === dlg) close(); });
  document.body.appendChild(dlg);
  dlg.showModal();
  const first = dlg.querySelector('input:not([type=hidden]):not([disabled]), textarea, select');
  if (first) first.focus();
  return { el: dlg, close };
}

function confirmDialog(message, { title = 'Are you sure?', confirm = 'Delete', danger = true } = {}) {
  return new Promise((resolve) => {
    let answered = false;
    const m = modal({
      title,
      body: h('p', null, message),
      actions: [
        btn('Cancel', { onClick: () => m.close() }),
        btn(confirm, { kind: danger ? 'primary' : 'primary', onClick: () => { answered = true; m.close(); } }),
      ],
      onClose: () => resolve(answered),
    });
    if (danger) $('.modal-foot .btn.primary', m.el).style.background = 'var(--bad)';
    $('.modal-foot .btn.primary', m.el).focus();
  });
}

/* ---- Tabs (roving focus, arrow keys) ---- */
function tabs(items, active, onChange, { label = 'Sections' } = {}) {
  const uid = `t${Math.random().toString(36).slice(2, 8)}`;
  const list = h('div', { class: 'tabs', role: 'tablist', 'aria-label': label });
  const panel = h('div', { role: 'tabpanel', tabindex: '-1', id: `${uid}-panel` });
  let cur = items.find((t) => t.id === active) ? active : items[0].id;
  const btns = items.map((t) => {
    const b = h('button', { type: 'button', role: 'tab', id: `${uid}-${t.id}`, 'aria-controls': `${uid}-panel`, 'aria-selected': 'false', tabindex: '-1' }, t.label,
      t.count != null ? h('span', { class: 'badge' }, String(t.count)) : null);
    b.addEventListener('click', () => select(t.id, true));
    b.addEventListener('keydown', (e) => {
      const i = items.findIndex((x) => x.id === t.id);
      let n = null;
      if (e.key === 'ArrowRight') n = (i + 1) % items.length;
      else if (e.key === 'ArrowLeft') n = (i - 1 + items.length) % items.length;
      else if (e.key === 'Home') n = 0;
      else if (e.key === 'End') n = items.length - 1;
      if (n != null) { e.preventDefault(); select(items[n].id, true); btns[n].focus(); }
    });
    list.appendChild(b);
    return b;
  });
  function select(id, user) {
    cur = id;
    items.forEach((t, i) => {
      const on = t.id === id;
      btns[i].setAttribute('aria-selected', String(on));
      btns[i].tabIndex = on ? 0 : -1;
      if (on) panel.setAttribute('aria-labelledby', btns[i].id);
    });
    clear(panel);
    const t = items.find((x) => x.id === id);
    const out = t.render(panel);
    if (out instanceof Node && out !== panel && !out.contains(panel)) panel.appendChild(out);
    if (user && onChange) onChange(id);
  }
  select(cur, false);
  const wrap = h('div', null, list, panel);
  wrap.select = (id) => select(id, false);
  return wrap;
}

/* ---- Sortable, filterable table ---- */
/**
 * columns: [{key, label, value?(row), render?(row), align?, sortable?=true, filter?=true, width?}]
 * opts: {rows, filterPlaceholder, emptyView, pageSize, onRowClick, tools (extra nodes), initialSort:{key,dir}}
 */
function dataTable(columns, rows, opts = {}) {
  const pageSize = opts.pageSize || 50;
  let sortKey = opts.initialSort ? opts.initialSort.key : null;
  let sortDir = opts.initialSort ? opts.initialSort.dir : 'asc';
  let filter = '';
  let shown = pageSize;
  const valueOf = (c, r) => (c.value ? c.value(r) : r[c.key]);
  const textOf = (c, r) => {
    const v = valueOf(c, r);
    if (v == null) return '';
    return Array.isArray(v) ? v.join(' ') : String(v);
  };

  const tbody = h('tbody');
  const theadRow = h('tr');
  const countEl = h('span', { class: 'count', 'aria-live': 'polite' });
  const moreWrap = h('div');
  const filterInput = opts.filter === false ? null : input({ type: 'search', placeholder: opts.filterPlaceholder || 'Filter…', 'aria-label': opts.filterPlaceholder || 'Filter table', 'data-search': '' });
  if (filterInput) filterInput.addEventListener('input', debounce(() => { filter = filterInput.value.trim().toLowerCase(); shown = pageSize; renderBody(); }, 120));

  columns.forEach((c) => {
    const th = h('th', { scope: 'col', class: c.align === 'right' ? 'right' : '', style: c.width ? { width: c.width } : null });
    if (c.sortable === false) th.textContent = c.label;
    else {
      th.appendChild(h('button', { type: 'button', class: 'sort', onclick: () => {
        if (sortKey === c.key) sortDir = sortDir === 'asc' ? 'desc' : 'asc';
        else { sortKey = c.key; sortDir = c.defaultDir || 'asc'; }
        renderHead();
        renderBody();
      } }, c.label, h('span', { class: 'arrow' }, icon('arrowUp', 12))));
    }
    th._col = c;
    theadRow.appendChild(th);
  });
  function renderHead() {
    for (const th of theadRow.children) {
      if (th._col.key === sortKey) th.setAttribute('aria-sort', sortDir === 'asc' ? 'ascending' : 'descending');
      else th.removeAttribute('aria-sort');
    }
  }
  function sorted() {
    let list = rows;
    if (filter) {
      const cols = columns.filter((c) => c.filter !== false);
      list = list.filter((r) => cols.some((c) => textOf(c, r).toLowerCase().includes(filter)));
    }
    if (opts.extraFilter) list = list.filter(opts.extraFilter);
    if (sortKey) {
      const c = columns.find((x) => x.key === sortKey);
      const dir = sortDir === 'asc' ? 1 : -1;
      list = [...list].sort((a, b) => {
        const va = valueOf(c, a); const vb = valueOf(c, b);
        if (va == null && vb == null) return 0;
        if (va == null) return 1;
        if (vb == null) return -1;
        if (typeof va === 'number' && typeof vb === 'number') return (va - vb) * dir;
        if (typeof va === 'boolean') return ((va === vb) ? 0 : va ? -1 : 1) * dir;
        return String(va).localeCompare(String(vb), undefined, { numeric: true, sensitivity: 'base' }) * dir;
      });
    }
    return list;
  }
  function renderBody() {
    clear(tbody);
    const list = sorted();
    countEl.textContent = list.length === rows.length ? fmt.plural(rows.length, 'row') : `${NF.format(list.length)} of ${NF.format(rows.length)}`;
    if (!list.length) {
      tbody.appendChild(h('tr', null, h('td', { colspan: columns.length },
        rows.length ? empty({ iconName: 'search', title: 'No matches', text: 'Nothing matches this filter. Try a shorter search.', compact: true })
          : (opts.emptyView || empty({ title: 'Nothing here yet', compact: true })))));
    }
    for (const r of list.slice(0, shown)) {
      const tr = h('tr', { class: opts.onRowClick ? 'clickable' : '' });
      if (opts.onRowClick) {
        tr.tabIndex = 0;
        tr.addEventListener('click', (e) => { if (!e.target.closest('button, a, input, select, label')) opts.onRowClick(r, e); });
        tr.addEventListener('keydown', (e) => { if (e.key === 'Enter' && e.target === tr) opts.onRowClick(r, e); });
      }
      for (const c of columns) {
        const v = c.render ? c.render(r) : valueOf(c, r);
        tr.appendChild(h('td', { class: [c.align === 'right' ? 'right num' : '', c.cls || ''].join(' ').trim() || null },
          v == null ? (c.naTip ? na(c.naTip) : '') : v));
      }
      tbody.appendChild(tr);
    }
    clear(moreWrap);
    if (list.length > shown) {
      moreWrap.appendChild(h('div', { class: 'tbl-more' }, btn(`Show ${Math.min(pageSize, list.length - shown)} more`, { size: 'sm', onClick: () => { shown += pageSize; renderBody(); } })));
    }
  }
  renderHead();
  renderBody();
  const tools = (filterInput || opts.tools) ? h('div', { class: 'table-tools' }, filterInput, opts.tools || null, countEl) : null;
  const el = h('div', { class: 'dtable' }, tools,
    h('div', { class: 'table-wrap' }, h('table', { class: 'tbl', 'aria-label': opts.label || null }, h('thead', null, theadRow), tbody)),
    moreWrap);
  el.refresh = renderBody;
  el.setRows = (r) => { rows = r; renderBody(); };
  return el;
}

/* ---- Charts (hand-drawn SVG) ---- */
function scoreColor(v) {
  if (v == null) return 'var(--faint)';
  if (v >= 80) return 'var(--ok)';
  if (v >= 50) return 'var(--sev-medium)';
  return 'var(--bad)';
}
function scoreRing(score, { size = 96, stroke = 9, title, caption, tip } = {}) {
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  const has = score != null && !Number.isNaN(Number(score));
  const v = has ? Math.max(0, Math.min(100, Number(score))) : 0;
  const ring = h('div', { class: 'ring', style: { width: `${size}px`, height: `${size}px` }, role: 'img',
    'aria-label': `${title || 'Score'}: ${has ? `${Math.round(v)} out of 100` : 'not available'}`, title: tip || null },
  s('svg', { width: size, height: size, viewBox: `0 0 ${size} ${size}` },
    s('circle', { class: 'ring-track', cx: size / 2, cy: size / 2, r, fill: 'none', 'stroke-width': stroke }),
    has ? s('circle', { class: 'ring-val', cx: size / 2, cy: size / 2, r, fill: 'none', stroke: scoreColor(v), 'stroke-width': stroke,
      'stroke-linecap': 'round', 'stroke-dasharray': c, 'stroke-dashoffset': c * (1 - v / 100) }) : null),
  h('div', { class: 'ring-label', 'aria-hidden': 'true' },
    h('span', { class: 'ring-num', style: { fontSize: `${Math.round(size * 0.28)}px`, color: has ? 'var(--text)' : 'var(--faint)' } }, has ? String(Math.round(v)) : '—')));
  if (!title && !caption) return ring;
  return h('div', { class: 'ring-wrap' }, ring, title ? h('div', { class: 'ring-title' }, title) : null, caption ? h('div', { class: 'ring-caption' }, caption) : null);
}

function donut(segments, { size = 148, stroke = 18, center, centerSub, linkFor } = {}) {
  const total = segments.reduce((a, x) => a + (x.value || 0), 0);
  const r = (size - stroke) / 2;
  const c = 2 * Math.PI * r;
  const svg = s('svg', { width: size, height: size, viewBox: `0 0 ${size} ${size}`, role: 'img',
    'aria-label': segments.map((x) => `${x.label}: ${x.value}`).join(', ') },
  s('circle', { cx: size / 2, cy: size / 2, r, fill: 'none', stroke: 'var(--surface-3)', 'stroke-width': stroke }));
  if (total > 0) {
    let offset = 0;
    const gap = segments.filter((x) => x.value > 0).length > 1 ? 2 : 0;
    for (const seg of segments) {
      if (!seg.value) continue;
      const len = (seg.value / total) * c;
      svg.appendChild(s('circle', { cx: size / 2, cy: size / 2, r, fill: 'none', stroke: seg.color, 'stroke-width': stroke,
        'stroke-dasharray': `${Math.max(0, len - gap)} ${c}`, 'stroke-dashoffset': -offset,
        transform: `rotate(-90 ${size / 2} ${size / 2})` }, s('title', null, `${seg.label}: ${seg.value}`)));
      offset += len;
    }
  }
  svg.appendChild(s('text', { x: size / 2, y: size / 2 + (centerSub ? 2 : 7), 'text-anchor': 'middle', 'font-size': 24, 'font-weight': 650, fill: 'var(--text)' }, center != null ? center : NF.format(total)));
  if (centerSub) svg.appendChild(s('text', { x: size / 2, y: size / 2 + 20, 'text-anchor': 'middle', 'font-size': 11, fill: 'var(--muted)' }, centerSub));
  const legend = h('div', { class: 'legend' }, segments.map((seg) => {
    const kids = [h('span', { class: 'sw', style: { background: seg.color } }), h('span', { style: { textTransform: 'capitalize' } }, seg.label), h('span', { class: 'lv' }, NF.format(seg.value || 0))];
    const href = linkFor ? linkFor(seg) : null;
    return href ? h('a', { class: 'legend-item', href }, kids) : h('div', { class: 'legend-item' }, kids);
  }));
  return h('div', { class: 'donut-wrap chart' }, svg, legend);
}

/** Horizontal bar chart. items: [{label, value, display?, highlight?}] */
function barChart(items, { max, format = (v) => NF.format(v), labelWidth = 150, barH = 22, gap = 10, width = 560 } = {}) {
  if (!items.length) return empty({ iconName: 'activity', title: 'No data', compact: true });
  const m = max || Math.max(...items.map((x) => x.value || 0), 1);
  const valW = Math.max(48, Math.max(...items.map((x) => String(x.display || format(x.value)).length)) * 7.5 + 12);
  const plotW = width - labelWidth - valW;
  const height = items.length * (barH + gap) - gap;
  const svg = s('svg', { viewBox: `0 0 ${width} ${height}`, role: 'img', 'aria-label': items.map((x) => `${x.label}: ${x.display || format(x.value)}`).join('; ') });
  items.forEach((it, i) => {
    const y = i * (barH + gap);
    const w = Math.max(2, ((it.value || 0) / m) * plotW);
    const label = it.label.length > 22 ? `${it.label.slice(0, 21)}…` : it.label;
    svg.appendChild(s('text', { x: labelWidth - 10, y: y + barH / 2 + 4, 'text-anchor': 'end', 'font-size': 12.5, 'font-weight': it.highlight ? 650 : 450, fill: it.highlight ? 'var(--accent-text)' : 'var(--text-2)' }, label, s('title', null, it.label)));
    svg.appendChild(s('rect', { x: labelWidth, y, width: plotW, height: barH, rx: 6, fill: 'var(--surface-2)' }));
    svg.appendChild(s('rect', { class: 'bar', x: labelWidth, y, width: w, height: barH, rx: 6, fill: it.highlight ? 'var(--accent)' : 'var(--faint)', opacity: it.highlight ? 1 : 0.55 }, s('title', null, `${it.label}: ${it.display || format(it.value)}`)));
    svg.appendChild(s('text', { x: labelWidth + plotW + 8, y: y + barH / 2 + 4, 'font-size': 12.5, 'font-weight': 600, fill: 'var(--text)' }, it.display || format(it.value)));
  });
  return h('div', { class: 'chart' }, svg);
}

function sparkline(values, { width = 120, height = 32, label = 'Trend' } = {}) {
  const pts = values.filter((v) => v != null);
  if (pts.length < 2) return null;
  const min = Math.min(...pts); const max = Math.max(...pts);
  const span = max - min || 1;
  const step = width / (pts.length - 1);
  const coords = pts.map((v, i) => [i * step, height - 3 - ((v - min) / span) * (height - 6)]);
  const d = coords.map((p, i) => `${i ? 'L' : 'M'}${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(' ');
  const area = `${d} L${width},${height} L0,${height} Z`;
  const last = coords[coords.length - 1];
  const gid = `sg${Math.random().toString(36).slice(2, 8)}`;
  return s('svg', { class: 'spark', width, height, viewBox: `0 0 ${width} ${height}`, role: 'img', 'aria-label': `${label}: ${pts.join(', ')}` },
    s('defs', null, s('linearGradient', { id: gid, x1: 0, y1: 0, x2: 0, y2: 1 },
      s('stop', { offset: '0', 'stop-color': 'var(--accent)', 'stop-opacity': '.28' }),
      s('stop', { offset: '1', 'stop-color': 'var(--accent)', 'stop-opacity': '0' }))),
    s('path', { d: area, fill: `url(#${gid})` }),
    s('path', { d, fill: 'none', stroke: 'var(--accent)', 'stroke-width': 1.75, 'stroke-linejoin': 'round', 'stroke-linecap': 'round' }),
    s('circle', { cx: last[0], cy: last[1], r: 2.5, fill: 'var(--accent)' }));
}

function progressBar(fraction, { label = 'Progress' } = {}) {
  const indet = fraction == null;
  const pct = indet ? 0 : Math.max(0, Math.min(100, fraction * 100));
  const bar = h('div', { class: `progress${indet ? ' indeterminate' : ''}`, role: 'progressbar', 'aria-label': label, 'aria-valuemin': '0', 'aria-valuemax': '100', 'aria-valuenow': indet ? null : String(Math.round(pct)) },
    h('span', { style: { width: `${pct}%` } }));
  bar.set = (f) => {
    const ind = f == null;
    bar.classList.toggle('indeterminate', ind);
    if (ind) bar.removeAttribute('aria-valuenow');
    else {
      const p = Math.max(0, Math.min(100, f * 100));
      bar.firstChild.style.width = `${p}%`;
      bar.setAttribute('aria-valuenow', String(Math.round(p)));
    }
  };
  return bar;
}

/* ---- Findings ---- */
function findingItem(f) {
  const sec = (title, content) => (content == null || content === '' ? null : h('div', { class: 'f-sec' }, h('h4', null, title), typeof content === 'string' ? h('div', { class: 'txt' }, content) : content));
  return h('details', { class: 'finding' },
    h('summary', null,
      h('span', { class: 'chev' }, icon('chevron', 14)),
      sevBadge(f.severity),
      h('div', { class: 'grow' },
        h('div', { class: 'f-title' }, f.title || f.code),
        f.url ? h('div', { class: 'f-url ellipsis', title: f.url }, f.url) : null),
      f.auto_fix ? badge('Auto-fix', 'accent', 'HEO can generate the fix for this') : null,
      f.category ? badge(f.category, 'outline') : null),
    h('div', { class: 'f-body' },
      sec('What we found', f.explanation),
      f.evidence ? sec('Evidence', codeBlock(typeof f.evidence === 'string' ? f.evidence : pretty(f.evidence), { label: 'Evidence', wrap: true, maxHeight: '220px' })) : null,
      sec('Why it matters', f.why),
      sec('How to fix', f.fix),
      f.example ? sec('Example', codeBlock(typeof f.example === 'string' ? f.example : pretty(f.example), { label: 'Example' })) : null,
      sec('Impact', f.impact),
      sec('How to verify', f.verify),
      h('div', { class: 'row small faint' }, h('span', null, 'Code: '), h('code', null, f.code || ''),
        f.url ? h('a', { href: `#/analyze?url=${encodeURIComponent(f.url)}`, style: { marginLeft: 'auto' } }, 'Analyze this page →') : null)));
}

/** Findings grouped by severity, with severity/category/text filters. */
function findingsView(items, { emptyText = 'No issues found. Nice work.' } = {}) {
  if (!items || !items.length) return empty({ iconName: 'checkCircle', title: 'No findings', text: emptyText, compact: true });
  const cats = Array.from(new Set(items.map((f) => f.category).filter(Boolean))).sort();
  const q = input({ type: 'search', placeholder: 'Search findings…', 'aria-label': 'Search findings', 'data-search': '' });
  const sevSel = select([{ value: '', label: 'All severities' }, ...SEVERITIES.map((x) => ({ value: x, label: x[0].toUpperCase() + x.slice(1) }))], '', { 'aria-label': 'Filter by severity', style: { width: 'auto' } });
  const catSel = select([{ value: '', label: 'All categories' }, ...cats.map((c) => ({ value: c, label: c }))], '', { 'aria-label': 'Filter by category', style: { width: 'auto' } });
  const list = h('div');
  const count = h('span', { class: 'small muted', 'aria-live': 'polite' });
  function render() {
    const text = q.value.trim().toLowerCase();
    const filtered = items.filter((f) => (!sevSel.value || f.severity === sevSel.value) && (!catSel.value || f.category === catSel.value)
      && (!text || [f.title, f.code, f.url, f.explanation, f.category].some((x) => x && String(x).toLowerCase().includes(text))));
    count.textContent = `${NF.format(filtered.length)} of ${NF.format(items.length)}`;
    clear(list);
    if (!filtered.length) { list.appendChild(empty({ iconName: 'search', title: 'No matches', text: 'Try another filter.', compact: true })); return; }
    for (const sev of SEVERITIES) {
      const group = filtered.filter((f) => f.severity === sev);
      if (!group.length) continue;
      const body = h('div');
      const LIMIT = 100;
      const renderGroup = (n) => {
        clear(body);
        group.slice(0, n).forEach((f) => body.appendChild(findingItem(f)));
        if (group.length > n) body.appendChild(h('div', { class: 'tbl-more', style: { border: 0 } }, btn(`Show ${Math.min(LIMIT, group.length - n)} more`, { size: 'sm', onClick: () => renderGroup(n + LIMIT) })));
      };
      renderGroup(LIMIT);
      list.appendChild(h('div', { class: 'sev-group' },
        h('div', { class: 'sev-group-head' }, h('span', { class: 'sw', style: { width: '10px', height: '10px', borderRadius: '3px', background: SEV_COLORS[sev] } }), h('h3', null, sev), badge(NF.format(group.length))),
        body));
    }
  }
  [q].forEach((x) => x.addEventListener('input', debounce(render, 120)));
  [sevSel, catSel].forEach((x) => x.addEventListener('change', render));
  render();
  return h('div', null, h('div', { class: 'row', style: { marginBottom: '12px' } }, h('div', { class: 'grow', style: { maxWidth: '320px' } }, q), sevSel, catSel, h('span', { style: { marginLeft: 'auto' } }, count)), list);
}

function severitySegments(summary) {
  return SEVERITIES.map((sv) => ({ label: sv, value: (summary && summary[sv]) || 0, color: SEV_COLORS[sv] }));
}

/* ---- Site picker ---- */
function siteSelect(sites, value, attrs = {}) {
  return select(sites.map((x) => ({ value: x.id, label: `${x.name || x.host}${x.name && x.host && x.name !== x.host ? ` — ${x.host}` : ''}` })), value, attrs);
}

/** Shows a site picker and calls render(siteId) on change. Remembers the last site. */
async function withSitePicker(root, ctx, render, { label = 'Site' } = {}) {
  const sites = await store.getSites();
  if (!sites.length) {
    mount(root, card({ body: empty({ iconName: 'sites', title: 'Add a site first', text: 'This page works per site. Add the website you want to optimise, then come back.', action: btn('Add site', { kind: 'primary', iconName: 'plus', href: '#/sites?new=1' }) }) }));
    return;
  }
  const want = Number(ctx.query.site) || store.lastSite();
  const initial = sites.find((x) => x.id === want) ? want : sites[0].id;
  const sel = siteSelect(sites, initial, { 'aria-label': label, style: { width: 'auto', minWidth: '220px' } });
  const body = h('div');
  sel.addEventListener('change', () => { store.setLastSite(sel.value); render(Number(sel.value), body); });
  mount(root, h('div', { class: 'row', style: { marginBottom: '16px' } }, h('label', { for: sel.id = 'sitePick', class: 'small muted' }, `${label}:`), sel), body);
  store.setLastSite(initial);
  render(initial, body);
}

/* =========================================================================
 * 6. Router, shell, command palette, keyboard shortcuts
 * ========================================================================= */

const NAV = [
  { group: 'Workspace', items: [
    { id: 'overview', label: 'Overview', icon: 'overview', href: '#/', key: 'o' },
    { id: 'sites', label: 'Sites', icon: 'sites', href: '#/sites', key: 's' },
    { id: 'crawls', label: 'Crawler', icon: 'crawl', href: '#/crawls', key: 'c' },
    { id: 'analyze', label: 'Page Analyzer', icon: 'analyze', href: '#/analyze', key: 'a' },
  ] },
  { group: 'AI search', items: [
    { id: 'aeo', label: 'AEO', icon: 'aeo', href: '#/aeo', key: 'e', desc: 'Answer engine optimisation' },
    { id: 'geo', label: 'GEO', icon: 'geo', href: '#/geo', key: 'g', desc: 'Generative engine readiness' },
    { id: 'visibility', label: 'AI Visibility', icon: 'visibility', href: '#/visibility', key: 'v' },
    { id: 'llms', label: 'AI Crawlers & llms.txt', icon: 'llms', href: '#/llms', key: 'l' },
  ] },
  { group: 'Search data', items: [
    { id: 'performance', label: 'Performance', icon: 'activity', href: '#/performance', key: 'w', desc: 'Core Web Vitals' },
    { id: 'ranks', label: 'Rank Tracker', icon: 'list', href: '#/ranks', key: 'r', desc: 'Google positions' },
    { id: 'analytics', label: 'Search & Traffic', icon: 'zap', href: '#/analytics', key: 'n', desc: 'Search Console, GA4, Bing' },
  ] },
  { group: 'Build', items: [
    { id: 'schema', label: 'Schema', icon: 'schema', href: '#/schema', key: 'j' },
    { id: 'keywords', label: 'Keywords', icon: 'keywords', href: '#/keywords', key: 'k' },
    { id: 'content', label: 'Content Studio', icon: 'sparkle', href: '#/content', key: 'x', desc: 'Analyse and write' },
    { id: 'backlinks', label: 'Backlinks', icon: 'link', href: '#/backlinks', key: 'b', desc: 'Links, gap, monitor' },
    { id: 'publishing', label: 'Publishing', icon: 'upload', href: '#/publishing', key: 'u', desc: 'WordPress & Shopify' },
  ] },
  { group: 'Agency', items: [
    { id: 'agent', label: 'Agent Hub', icon: 'terminal', href: '#/agent', key: 'h', desc: 'Playbooks, setup, plans' },
    { id: 'clients', label: 'Clients', icon: 'folder', href: '#/clients', key: 'y', desc: 'Targets, estimates, progress' },
    { id: 'alerts', label: 'Alerts', icon: 'alert', href: '#/alerts', key: 'q', desc: 'Drops, gains, losses' },
    { id: 'mentions', label: 'Brand Mentions', icon: 'search', href: '#/mentions', key: 'f', desc: 'Who names you, who links' },
    { id: 'delivery', label: 'Report Delivery', icon: 'mail', href: '#/delivery', key: 'd', desc: 'Email and webhooks' },
    { id: 'local', label: 'Local SEO', icon: 'pin', href: '#/local', key: '1', desc: 'Locations, NAP, schema' },
    { id: 'plugins', label: 'Plugins', icon: 'layers', href: '#/plugins', key: 'z', desc: 'Extensions' },
  ] },
  { group: 'Connect', items: [
    { id: 'integrations', label: 'Integrations', icon: 'link', href: '#/integrations', key: 'i', desc: 'Data providers' },
    { id: 'providers', label: 'AI Providers', icon: 'providers', href: '#/providers', key: 'p' },
    { id: 'mcp', label: 'MCP Hub', icon: 'mcp', href: '#/mcp', key: 'm' },
    { id: 'automations', label: 'Automations', icon: 'automations', href: '#/automations', key: 't' },
  ] },
  { group: '', items: [
    { id: 'team', label: 'Team', icon: 'users', href: '#/team', key: '2' },
    { id: 'settings', label: 'Settings', icon: 'settings', href: '#/settings', key: ',' },
  ] },
];
const NAV_ITEMS = NAV.flatMap((g) => g.items);
const navById = (id) => NAV_ITEMS.find((x) => x.id === id);

const ROUTES = [
  ['', pageOverview, 'overview'],
  ['sites', pageSites, 'sites'],
  ['sites/:id', pageSiteDetail, 'sites'],
  ['sites/:id/:tab', pageSiteDetail, 'sites'],
  ['crawls', pageCrawls, 'crawls'],
  ['crawls/:id', pageCrawlDetail, 'crawls'],
  ['crawls/:id/:tab', pageCrawlDetail, 'crawls'],
  ['analyze', pageAnalyze, 'analyze'],
  ['aeo', pageAeo, 'aeo'],
  ['geo', pageGeo, 'geo'],
  ['visibility', pageVisibility, 'visibility'],
  ['visibility/:id', pageVisibilityRun, 'visibility'],
  ['llms', pageLlms, 'llms'],
  ['schema', pageSchema, 'schema'],
  ['keywords', pageKeywords, 'keywords'],
  ['providers', pageProviders, 'providers'],
  ['mcp', pageMcp, 'mcp'],
  ['automations', pageAutomations, 'automations'],
  ['settings', pageSettings, 'settings'],
  ['integrations', pageIntegrations, 'integrations'],
  ['performance', pagePerformance, 'performance'],
  ['ranks', pageRanks, 'ranks'],
  ['analytics', pageAnalytics, 'analytics'],
  ['compare', pageCompare, 'crawls'],
  ['content', pageContent, 'content'],
  ['backlinks', pageBacklinks, 'backlinks'],
  ['publishing', pagePublishing, 'publishing'],
  ['agent', pageAgent, 'agent'],
  ['clients', pageClients, 'clients'],
  ['clients/:id', pageClientDetail, 'clients'],
  ['alerts', pageAlerts, 'alerts'],
  ['plugins', pagePlugins, 'plugins'],
  ['mentions', pageMentions, 'mentions'],
  ['local', pageLocal, 'local'],
  ['team', pageTeam, 'team'],
  ['delivery', pageDelivery, 'delivery'],
];

function parseHash() {
  const raw = location.hash.replace(/^#\/?/, '');
  const [path, query = ''] = raw.split('?');
  const segs = path.split('/').filter(Boolean).map(decodeURIComponent);
  const q = Object.fromEntries(new URLSearchParams(query));
  for (const [pattern, fn, nav] of ROUTES) {
    const ps = pattern.split('/').filter(Boolean);
    if (ps.length !== segs.length) continue;
    const params = {};
    let ok = true;
    ps.forEach((p, i) => {
      if (p.startsWith(':')) params[p.slice(1)] = segs[i];
      else if (p !== segs[i]) ok = false;
    });
    if (ok) return { fn, nav, params, query: q, path };
  }
  return { fn: pageNotFound, nav: null, params: {}, query: q, path };
}

const go = (hash) => { if (location.hash === hash) router(); else location.hash = hash; };
/** Change the URL without re-rendering (used by in-page tabs). */
const replaceHash = (hash) => { if (location.hash !== hash) history.replaceState(null, '', hash); };

let currentView = null;

function router() {
  if (currentView) currentView.cleanups.forEach((fn) => { try { fn(); } catch { /* ignore */ } });
  const r = parseHash();
  const main = $('#main');
  const root = h('div', { class: 'view' });
  mount(main, root);
  const view = { cleanups: [] };
  currentView = view;
  const navItem = r.nav ? navById(r.nav) : null;
  const ctx = {
    params: r.params,
    query: r.query,
    root,
    alive: () => currentView === view,
    on(kind, fn) { view.cleanups.push(bus.on(kind, fn)); },
    cleanup(fn) { view.cleanups.push(fn); },
    interval(fn, ms) { const t = setInterval(fn, ms); view.cleanups.push(() => clearInterval(t)); },
    crumbs(list) { setCrumbs(list); },
  };
  setCrumbs(navItem ? [{ label: navItem.label }] : [{ label: 'Not found' }]);
  document.title = `${navItem ? navItem.label : 'HEO'} · HEO`;
  $$('#nav a').forEach((a) => { if (a.dataset.id === r.nav) a.setAttribute('aria-current', 'page'); else a.removeAttribute('aria-current'); });
  closeSidebar();
  window.scrollTo(0, 0);
  Promise.resolve()
    .then(() => r.fn(ctx))
    .catch((err) => { console.error(err); if (ctx.alive()) append(root, errorBox(err, () => router())); })
    .finally(() => {
      if (!ctx.alive()) return;
      const title = $('.page-title', root);
      const ae = document.activeElement;
      if (title && !(ae && ae.closest && ae.closest('input, textarea, select, dialog'))) title.focus({ preventScroll: true });
    });
}

function setCrumbs(list) {
  const el = $('#crumbs');
  clear(el);
  const items = [{ label: 'HEO', href: '#/' }, ...list];
  items.forEach((c, i) => {
    if (i) el.appendChild(h('span', { class: 'sep', 'aria-hidden': 'true' }, icon('chevron', 12)));
    const last = i === items.length - 1;
    el.appendChild(last ? h('span', { class: 'cur', 'aria-current': 'page' }, c.label) : h('a', { href: c.href || '#/' }, c.label));
  });
  if (list.length) document.title = `${list[list.length - 1].label} · HEO`;
}

function buildNav() {
  const nav = $('#nav');
  clear(nav);
  for (const g of NAV) {
    nav.appendChild(h('div', { class: 'nav-group' },
      g.group ? h('div', { class: 'nav-label' }, g.group) : null,
      g.items.map((it) => h('a', { href: it.href, 'data-id': it.id, title: `${it.label} (g then ${it.key})` },
        icon(it.icon, 17), h('span', null, it.label), h('span', { class: 'nav-key', 'aria-hidden': 'true' }, `g ${it.key}`)))));
  }
}

function openSidebar() { $('#sidebar').classList.add('open'); $('#menuBtn').setAttribute('aria-expanded', 'true'); }
function closeSidebar() { $('#sidebar').classList.remove('open'); $('#menuBtn').setAttribute('aria-expanded', 'false'); }

function showTokenBanner(msg) {
  const host = $('#banner');
  if (host.firstChild) return;
  const inp = input({ type: 'password', placeholder: 'Paste the API token', 'aria-label': 'API token', style: { maxWidth: '320px' } });
  const save = () => {
    const v = inp.value.trim();
    if (!v) return;
    try { sessionStorage.setItem('heo-token', v); } catch { /* ignore */ }
    clear(host);
    store.sites = null;
    bus.connect();
    router();
    toast('Token saved for this browser session', { type: 'success' });
  };
  inp.addEventListener('keydown', (e) => { if (e.key === 'Enter') save(); });
  mount(host, alertBox('warn', msg || 'No API token', 'HEO injects the token automatically when you open it from the desktop app or from a loopback address. You can also paste the token that "heo serve" printed in your terminal.',
    h('div', { class: 'row mt-8' }, inp, btn('Use token', { kind: 'primary', size: 'sm', onClick: save }))));
}

/* ---- Command palette ---- */
function fuzzy(query, text) {
  const q = query.toLowerCase().replace(/\s+/g, ' ').trim();
  const t = text.toLowerCase();
  if (!q) return { score: 0, idx: [] };
  let ti = 0; let score = 0; let last = -2;
  const idx = [];
  for (const ch of q) {
    if (ch === ' ') continue;
    const pos = t.indexOf(ch, ti);
    if (pos < 0) return null;
    score += 1;
    if (pos === last + 1) score += 3;
    if (pos === 0 || /[\s\-/:.&]/.test(t[pos - 1])) score += 2;
    idx.push(pos);
    last = pos;
    ti = pos + 1;
  }
  if (t.includes(q)) score += 6;
  if (t.startsWith(q)) score += 4;
  score -= t.length * 0.02;
  return { score, idx };
}

function highlight(text, idx) {
  const set = new Set(idx);
  const out = [];
  let buf = '';
  let inMatch = false;
  for (let i = 0; i < text.length; i++) {
    const m = set.has(i);
    if (m !== inMatch) { if (buf) out.push(inMatch ? h('b', null, buf) : buf); buf = ''; inMatch = m; }
    buf += text[i];
  }
  if (buf) out.push(inMatch ? h('b', null, buf) : buf);
  return out;
}

function paletteCommands() {
  const cmds = [
    ...NAV_ITEMS.map((n) => ({ label: `Go to ${n.label}`, kind: 'Page', icon: n.icon, keys: n.desc || '', run: () => go(n.href) })),
    { label: 'New crawl', kind: 'Action', icon: 'crawl', run: () => go('#/crawls?new=1') },
    { label: 'Add site', kind: 'Action', icon: 'plus', run: () => go('#/sites?new=1') },
    { label: 'Analyze a URL', kind: 'Action', icon: 'analyze', run: () => go('#/analyze') },
    { label: 'Run an AEO audit', kind: 'Action', icon: 'aeo', run: () => go('#/aeo') },
    { label: 'Check GEO readiness', kind: 'Action', icon: 'geo', run: () => go('#/geo') },
    { label: 'Audit AI crawler access', kind: 'Action', icon: 'shield', run: () => go('#/llms?tab=access') },
    { label: 'Generate llms.txt', kind: 'Action', icon: 'llms', run: () => go('#/llms?tab=generate') },
    { label: 'Validate llms.txt', kind: 'Action', icon: 'checkCircle', run: () => go('#/llms?tab=validate') },
    { label: 'Run an AI visibility check', kind: 'Action', icon: 'visibility', run: () => go('#/visibility') },
    { label: 'Generate schema (JSON-LD)', kind: 'Action', icon: 'schema', run: () => go('#/schema') },
    { label: 'Validate structured data', kind: 'Action', icon: 'schema', run: () => go('#/schema?tab=validate') },
    { label: 'Add keywords', kind: 'Action', icon: 'keywords', run: () => go('#/keywords') },
    { label: 'Add an AI provider', kind: 'Action', icon: 'providers', run: () => go('#/providers') },
    { label: 'Connect an external MCP server', kind: 'Action', icon: 'mcp', run: () => go('#/mcp?tab=external') },
    { label: 'Copy MCP config for Claude Desktop', kind: 'Action', icon: 'copy', run: async () => { const c = await GET('/mcp/config'); copyText(c.claude_desktop_json || ''); } },
    { label: 'Create an automation', kind: 'Action', icon: 'automations', run: () => go('#/automations?new=1') },
    { label: 'Toggle dark mode', kind: 'Action', icon: 'moon', run: () => theme.toggle() },
    { label: 'Show keyboard shortcuts', kind: 'Help', icon: 'command', run: () => showShortcuts() },
  ];
  for (const st of store.sites || []) {
    cmds.push({ label: `Open site: ${st.name || st.host}`, kind: 'Site', icon: 'sites', keys: st.host, run: () => go(`#/sites/${st.id}`) });
    cmds.push({ label: `Crawl ${st.name || st.host}`, kind: 'Site', icon: 'crawl', keys: st.host, run: () => go(`#/crawls?site=${st.id}&new=1`) });
  }
  return cmds;
}

let paletteOpen = null;
function openPalette() {
  if (paletteOpen) { paletteOpen.close(); return; }
  if (!store.sites) store.getSites().then(() => { if (paletteOpen) paletteOpen.refresh(); }).catch(() => {});
  const dlg = h('dialog', { class: 'palette', 'aria-label': 'Command palette' });
  const inp = h('input', { type: 'text', placeholder: 'Type a page, action or site…', 'aria-label': 'Search commands', role: 'combobox', 'aria-expanded': 'true', 'aria-controls': 'palList', 'aria-autocomplete': 'list', autocomplete: 'off', spellcheck: 'false' });
  const list = h('ul', { class: 'pal-list', id: 'palList', role: 'listbox', 'aria-label': 'Commands' });
  let results = [];
  let sel = 0;
  function render() {
    const q = inp.value;
    const cmds = paletteCommands();
    results = cmds.map((c) => ({ c, m: fuzzy(q, c.label) || (c.keys ? (fuzzy(q, c.keys) ? { score: fuzzy(q, c.keys).score - 3, idx: [] } : null) : null) }))
      .filter((x) => x.m)
      .sort((a, b) => b.m.score - a.m.score)
      .slice(0, 30);
    if (!q) results = results.filter((x) => x.c.kind !== 'Site' || x.c.label.startsWith('Open'));
    sel = Math.min(sel, Math.max(0, results.length - 1));
    clear(list);
    if (!results.length) { list.appendChild(h('li', { class: 'pal-empty', role: 'option', 'aria-disabled': 'true' }, 'No matching pages or actions')); inp.removeAttribute('aria-activedescendant'); return; }
    results.forEach((r, i) => {
      const li = h('li', { role: 'option', id: `pal-${i}`, 'aria-selected': String(i === sel) },
        icon(r.c.icon, 16), h('span', null, highlight(r.c.label, r.m.idx)), h('span', { class: 'pal-kind' }, r.c.kind));
      li.addEventListener('mousemove', () => { if (sel !== i) { sel = i; updateSel(); } });
      li.addEventListener('click', () => run(i));
      list.appendChild(li);
    });
    updateSel();
  }
  function updateSel() {
    $$('li[role=option]', list).forEach((li, i) => li.setAttribute('aria-selected', String(i === sel)));
    const cur = $(`#pal-${sel}`, list);
    if (cur) { inp.setAttribute('aria-activedescendant', cur.id); cur.scrollIntoView({ block: 'nearest' }); }
  }
  function run(i) {
    const r = results[i];
    if (!r) return;
    close();
    Promise.resolve(r.c.run()).catch(toastError);
  }
  function close() { if (dlg.open) dlg.close(); }
  inp.addEventListener('input', () => { sel = 0; render(); });
  inp.addEventListener('keydown', (e) => {
    if (e.key === 'ArrowDown') { e.preventDefault(); sel = (sel + 1) % Math.max(1, results.length); updateSel(); }
    else if (e.key === 'ArrowUp') { e.preventDefault(); sel = (sel - 1 + results.length) % Math.max(1, results.length); updateSel(); }
    else if (e.key === 'Enter') { e.preventDefault(); run(sel); }
  });
  append(dlg, [
    h('div', { class: 'pal-input' }, icon('search', 18), inp, h('kbd', null, 'Esc')),
    list,
    h('div', { class: 'pal-foot' }, h('span', null, h('kbd', null, '↑'), h('kbd', null, '↓'), 'navigate'), h('span', null, h('kbd', null, '↵'), 'open'), h('span', null, h('kbd', null, 'g'), '+ key jumps to a page')),
  ]);
  dlg.addEventListener('click', (e) => { if (e.target === dlg) close(); });
  dlg.addEventListener('close', () => { dlg.remove(); paletteOpen = null; });
  document.body.appendChild(dlg);
  dlg.showModal();
  inp.focus();
  paletteOpen = { close, refresh: render };
  render();
}

function showShortcuts() {
  const mod = isMac() ? '⌘' : 'Ctrl';
  const rows = [
    [[mod, 'K'], 'Open the command palette'],
    [['/'], 'Focus search on this page'],
    [['?'], 'Show this help'],
    ...NAV_ITEMS.map((n) => [['g', n.key], n.label]),
  ];
  modal({
    title: 'Keyboard shortcuts',
    body: h('div', { class: 'shortcut-list' }, rows.flatMap(([keys, label]) => [h('span', null, label), h('span', { class: 'keys' }, keys.map((k) => h('kbd', null, k)))])),
    actions: [btn('Close', { onClick: () => $('dialog.modal[open]') && $('dialog.modal[open]').close() })],
  });
}

function isMac() {
  const p = (navigator.userAgentData && navigator.userAgentData.platform) || navigator.platform || '';
  return /mac|iphone|ipad/i.test(p);
}

let gPending = 0;
function onGlobalKey(e) {
  if ((e.metaKey || e.ctrlKey) && !e.altKey && e.key.toLowerCase() === 'k') { e.preventDefault(); openPalette(); return; }
  if (e.metaKey || e.ctrlKey || e.altKey) return;
  const t = e.target;
  const typing = t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
  if (typing || document.querySelector('dialog[open]')) return;
  if (e.key === '/') {
    e.preventDefault();
    const target = $$('#main [data-search]').find((x) => x.offsetParent !== null);
    if (target) { target.focus(); target.select && target.select(); } else openPalette();
    return;
  }
  if (e.key === '?') { e.preventDefault(); showShortcuts(); return; }
  if (gPending && Date.now() - gPending < 1200) {
    gPending = 0;
    const n = NAV_ITEMS.find((x) => x.key === e.key.toLowerCase());
    if (n) { e.preventDefault(); go(n.href); }
    return;
  }
  if (e.key === 'g') { gPending = Date.now(); }
}

function pageNotFound(ctx) {
  append(ctx.root, pageHead('Page not found'), card({ body: empty({ iconName: 'search', title: 'There is no page at this address', text: 'Use the sidebar or press Ctrl/⌘ K to find what you need.', action: btn('Go to Overview', { kind: 'primary', href: '#/' }) }) }));
}

/* =========================================================================
 * 7. Pages
 * ========================================================================= */

/* -------------------------------------------------------------------------
 * 7.1 Overview
 * ------------------------------------------------------------------------- */

function kpiCard({ label, value, iconName, href, foot, tip }) {
  const kids = [
    h('div', { class: 'kpi-label' }, h('span', { class: 'kpi-icon' }, icon(iconName, 15)), label),
    h('div', { class: 'kpi-value', title: tip || null }, value),
    foot ? h('div', { class: 'kpi-foot' }, foot) : null,
  ];
  return href ? h('a', { class: 'card kpi', href }, kids) : h('div', { class: 'card kpi' }, kids);
}

function analyzeBox({ placeholder = 'https://example.com/page', label = 'Analyze', target = '#/analyze' } = {}) {
  const inp = input({ type: 'url', placeholder, 'aria-label': 'URL to analyze', class: 'input input-lg' });
  const form = h('form', { class: 'inline-form', onsubmit: (e) => {
    e.preventDefault();
    const url = normalizeUrl(inp.value);
    if (!validUrl(url)) { toast('Enter a full web address, for example https://example.com', { type: 'error' }); inp.focus(); return; }
    go(`${target}?url=${encodeURIComponent(url)}`);
  } }, inp, h('button', { class: 'btn primary', type: 'submit', style: { height: '40px' } }, icon('analyze', 15), label));
  return form;
}

async function pageOverview(ctx) {
  const root = ctx.root;
  append(root, pageHead('Overview', 'Your local command centre for classic SEO, answer engines (AEO) and generative AI search (GEO).', [
    btn('Analyze a URL', { iconName: 'analyze', href: '#/analyze' }),
    btn('New crawl', { kind: 'primary', iconName: 'crawl', href: '#/crawls?new=1' }),
  ]));
  const body = h('div', { class: 'stack' });
  root.appendChild(body);

  const load = async () => {
    mount(body, loadingBlocks(4));
    let ov;
    try { [ov] = await Promise.all([GET('/overview'), store.getSites(true)]); } catch (err) { mount(body, errorBox(err, load)); return; }
    const issues = ov.issues || {};
    const totalIssues = SEVERITIES.reduce((a, k) => a + (issues[k] || 0), 0);
    clear(body);

    if (!ov.sites) {
      body.appendChild(card({ cls: 'welcome', body: h('div', { class: 'stack' },
        h('div', null, h('h2', null, 'Welcome to HEO'), h('p', { class: 'muted' }, 'Everything runs on this computer. Three steps to your first audit:')),
        h('div', { class: 'grid g-3' },
          stepCard(1, 'Add your site', 'Tell HEO your website, brand name and competitors.', btn('Add site', { kind: 'primary', iconName: 'plus', size: 'sm', href: '#/sites?new=1' })),
          stepCard(2, 'Run a crawl', 'Crawl the site to get technical, content and AI-readiness findings.', btn('Open crawler', { size: 'sm', iconName: 'crawl', href: '#/crawls' })),
          stepCard(3, 'Connect an AI provider', 'Optional: measure how often AI assistants mention and cite you.', btn('Add provider', { size: 'sm', iconName: 'providers', href: '#/providers' })))) }));
    }

    body.appendChild(h('div', { class: 'grid g-4' },
      kpiCard({ label: 'Sites', value: NF.format(ov.sites || 0), iconName: 'sites', href: '#/sites' }),
      kpiCard({ label: 'Crawls', value: NF.format(ov.crawls || 0), iconName: 'crawl', href: '#/crawls', foot: `${NF.format(ov.pages || 0)} pages crawled` }),
      kpiCard({ label: 'Open issues', value: NF.format(totalIssues), iconName: 'alert', href: '#/crawls', foot: issues.critical ? `${NF.format(issues.critical)} critical` : 'No critical issues' }),
      kpiCard({ label: 'AI visibility runs', value: NF.format(ov.visibility_runs || 0), iconName: 'visibility', href: '#/visibility', foot: `${fmt.plural(ov.providers || 0, 'provider')} connected` }),
    ));

    const scores = (ov.latest_crawls || []).filter((c) => c.score != null).sort((a, b) => new Date(a.started_at) - new Date(b.started_at)).map((c) => c.score);
    const spark = sparkline(scores, { width: 140, height: 36, label: 'Recent HEO health scores' });

    body.appendChild(h('div', { class: 'grid g-main-side' },
      card({ title: 'Analyze any URL', sub: 'SEO, AEO and GEO checks for one page, no crawl needed.', body: h('div', { class: 'stack-sm' }, analyzeBox(),
        h('div', { class: 'row small muted' }, 'Or run a focused check:',
          h('a', { href: '#/aeo' }, 'AEO audit'), '·', h('a', { href: '#/geo' }, 'GEO readiness'), '·', h('a', { href: '#/llms?tab=access' }, 'AI crawler access'))) }),
      card({ title: 'Issues by severity', sub: 'From the latest crawl of each site', body: totalIssues
        ? donut(severitySegments(issues), { center: NF.format(totalIssues), centerSub: 'issues', linkFor: () => '#/crawls' })
        : empty({ iconName: 'checkCircle', title: ov.crawls ? 'No open issues' : 'No crawl yet', text: ov.crawls ? 'Your latest crawls found nothing to fix.' : 'Run a crawl to see issues here.', compact: true }) }),
    ));

    const crawls = ov.latest_crawls || [];
    body.appendChild(h('div', { class: 'grid g-main-side' },
      card({ title: 'Latest crawls', actions: [spark ? h('span', { title: 'HEO health score trend' }, spark) : null, btn('All crawls', { size: 'sm', kind: 'ghost', href: '#/crawls' })], flush: true,
        body: crawls.length ? crawlsTable(crawls, { filter: false, compact: true })
          : empty({ iconName: 'crawl', title: 'No crawls yet', text: 'Start a crawl to audit a whole site.', action: btn('New crawl', { kind: 'primary', size: 'sm', href: '#/crawls?new=1' }), compact: true }) }),
      card({ title: 'Connected', body: h('dl', { class: 'dl' },
        h('dt', null, 'AI providers'), h('dd', null, h('a', { href: '#/providers' }, NF.format(ov.providers || 0))),
        h('dt', null, 'MCP servers'), h('dd', null, h('a', { href: '#/mcp?tab=external' }, NF.format(ov.mcp_servers || 0))),
        h('dt', null, 'Automations'), h('dd', null, h('a', { href: '#/automations' }, NF.format(ov.automations || 0))),
        h('dt', null, 'Pages crawled'), h('dd', null, NF.format(ov.pages || 0))) }),
    ));

    const findings = ov.recent_findings || [];
    body.appendChild(card({ title: 'Top findings', sub: 'Highest severity first', body: findings.length ? h('div', null, findings.map(findingItem))
      : empty({ iconName: 'checkCircle', title: 'Nothing to fix yet', text: ov.crawls ? 'No findings in recent crawls.' : 'Findings appear after your first crawl or page analysis.', compact: true }) }));
  };
  await load();
  ctx.on('crawl_done', debounce(() => { if (ctx.alive()) load(); }, 800));
}

function stepCard(n, title, text, action) {
  return h('div', { class: 'card', style: { padding: '16px', boxShadow: 'none', background: 'var(--surface-2)' } },
    h('div', { class: 'row' }, h('span', { class: 'badge accent' }, `Step ${n}`)),
    h('h3', { style: { margin: '8px 0 4px' } }, title), h('p', { class: 'muted small' }, text), action);
}

/* -------------------------------------------------------------------------
 * 7.2 Sites
 * ------------------------------------------------------------------------- */

function siteForm(existing, onSaved) {
  const url = input({ type: 'url', placeholder: 'https://example.com', value: existing ? existing.url : '', required: true });
  const name = input({ placeholder: 'My website', value: existing ? existing.name || '' : '' });
  const brand = input({ placeholder: 'Brand name as people say it', value: existing ? existing.brand || '' : '' });
  const competitors = chipsInput(existing ? existing.competitors || [] : [], { placeholder: 'competitor.com or Brand, then Enter', label: 'competitor' });
  const aliases = chipsInput(existing ? existing.aliases || [] : [], { placeholder: 'Other names for your brand, then Enter', label: 'alias' });
  const err = h('div');
  const save = async () => {
    clear(err);
    const u = normalizeUrl(url.value);
    if (!validUrl(u)) { mount(err, alertBox('error', null, 'Enter the full address of the site, for example https://example.com')); url.focus(); return; }
    const body = { url: u, name: name.value.trim() || undefined, brand: brand.value.trim() || undefined, competitors: competitors.getValues(), aliases: aliases.getValues() };
    const site = existing ? await PUT(`/sites/${existing.id}`, body) : await POST('/sites', body);
    await store.getSites(true);
    m.close();
    toast(existing ? 'Site updated' : `Added ${site.name || site.host}`, { type: 'success' });
    if (onSaved) onSaved(site);
  };
  const form = h('form', { class: 'stack', onsubmit: (e) => { e.preventDefault(); runBusy($('.modal-foot .btn.primary', m.el), save); } },
    field('Website URL', url, { required: true, hint: 'The home page HEO starts crawling from.' }),
    h('div', { class: 'grid g-2' }, field('Name', name), field('Brand', brand, { hint: 'Used to detect mentions in AI answers.' })),
    field('Competitors', competitors, { hint: 'Domains or brand names. Used for share of voice.' }),
    field('Brand aliases', aliases, { hint: 'Abbreviations, old names, product names.' }),
    err, h('button', { type: 'submit', hidden: true }));
  const m = modal({
    title: existing ? `Edit ${existing.name || existing.host}` : 'Add a site',
    body: form,
    actions: [btn('Cancel', { onClick: () => m.close() }), btn(existing ? 'Save changes' : 'Add site', { kind: 'primary', onClick: save })],
  });
  return m;
}

async function deleteSite(site) {
  const ok = await confirmDialog(`Delete ${site.name || site.host}? Its crawls, findings, keywords and prompts are removed from this computer.`, { title: 'Delete site?' });
  if (!ok) return false;
  await DEL(`/sites/${site.id}`);
  await store.getSites(true);
  toast('Site deleted', { type: 'success' });
  return true;
}

async function quickCrawl(siteId) {
  const c = await POST('/crawls', { site_id: Number(siteId) });
  toast(`Crawl #${c.id} started`, { type: 'success', action: { label: 'View', run: () => go(`#/crawls/${c.id}`) } });
  return c;
}

function scoreCell(score) {
  if (score == null) return na('No finished crawl yet');
  return h('span', { class: 'row', style: { gap: '6px', flexWrap: 'nowrap' }, title: 'HEO health score (0–100), not a Google metric' },
    h('span', { style: { width: '8px', height: '8px', borderRadius: '50%', background: scoreColor(score) } }), h('b', { class: 'num' }, String(Math.round(score))));
}

async function pageSites(ctx) {
  const root = ctx.root;
  const body = h('div');
  const openAdd = () => siteForm(null, (st) => go(`#/sites/${st.id}`));
  append(root, pageHead('Sites', 'The websites you optimise. Each site is a workspace with its crawls, findings, keywords and AI visibility.', [
    btn('Add site', { kind: 'primary', iconName: 'plus', onClick: openAdd }),
  ]), body);

  const load = () => asyncSection(body, () => store.getSites(true), (sites) => {
    if (!sites.length) {
      return card({ body: empty({ iconName: 'sites', title: 'No sites yet', text: 'Add the website you want to optimise. You can add competitors and brand aliases too.', action: btn('Add your first site', { kind: 'primary', iconName: 'plus', onClick: openAdd }) }) });
    }
    return card({ flush: true, body: dataTable([
      { key: 'name', label: 'Site', value: (r) => r.name || r.host, render: (r) => h('div', null, h('a', { class: 'cell-main', href: `#/sites/${r.id}` }, r.name || r.host), h('div', { class: 'cell-sub' }, r.url)) },
      { key: 'brand', label: 'Brand', render: (r) => r.brand || h('span', { class: 'faint' }, 'Not set') },
      { key: 'competitors', label: 'Competitors', value: (r) => (r.competitors || []).length, render: (r) => (r.competitors || []).length ? h('span', { title: r.competitors.join(', ') }, fmt.plural(r.competitors.length, 'competitor')) : h('span', { class: 'faint' }, 'None') },
      { key: 'last_score', label: 'Health score', align: 'right', defaultDir: 'desc', render: (r) => scoreCell(r.last_score) },
      { key: 'last_crawl_id', label: 'Last crawl', render: (r) => r.last_crawl_id ? h('a', { href: `#/crawls/${r.last_crawl_id}` }, `#${r.last_crawl_id}`) : na('Not crawled yet') },
      { key: 'created_at', label: 'Added', render: (r) => fmt.time(r.created_at) },
      { key: 'actions', label: '', sortable: false, filter: false, render: (r) => h('div', { class: 'row', style: { justifyContent: 'flex-end', flexWrap: 'nowrap' } },
        btn('Crawl', { size: 'xs', iconName: 'play', onClick: () => quickCrawl(r.id) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'edit', title: `Edit ${r.name || r.host}`, onClick: () => siteForm(r, () => load()) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', title: `Delete ${r.name || r.host}`, onClick: async () => { if (await deleteSite(r)) load(); } })) },
    ], sites, { filterPlaceholder: 'Filter sites…', onRowClick: (r) => go(`#/sites/${r.id}`), label: 'Sites' }) });
  });
  await load();
  if (ctx.query.new) { replaceHash('#/sites'); openAdd(); }
}

/* Site workspace */
async function pageSiteDetail(ctx) {
  const id = Number(ctx.params.id);
  const root = ctx.root;
  root.appendChild(loading());
  let site;
  try { await store.getSites(true); site = store.siteById(id); } catch (err) { mount(root, errorBox(err, () => router())); return; }
  if (!site) {
    mount(root, pageHead('Site not found'), card({ body: empty({ iconName: 'sites', title: 'This site does not exist', text: 'It may have been deleted.', action: btn('All sites', { href: '#/sites', kind: 'primary' }) }) }));
    return;
  }
  store.setLastSite(id);
  ctx.crumbs([{ label: 'Sites', href: '#/sites' }, { label: site.name || site.host }]);
  const tabList = [
    { id: 'overview', label: 'Overview', render: (el) => siteOverviewTab(site, el, ctx) },
    { id: 'crawls', label: 'Crawls', render: (el) => siteCrawlsTab(site, el, ctx) },
    { id: 'findings', label: 'Findings', render: (el) => siteFindingsTab(site, el) },
    { id: 'keywords', label: 'Keywords', render: (el) => keywordsPanel(site.id, el) },
    { id: 'visibility', label: 'AI Visibility', render: (el) => siteVisibilityTab(site, el) },
    { id: 'llms', label: 'llms.txt', render: (el) => el.appendChild(llmsGenerator({ siteId: site.id })) },
  ];
  mount(root,
    pageHead(site.name || site.host, h('span', null, h('a', { href: site.url, target: '_blank', rel: 'noopener noreferrer' }, site.url, ' ', icon('external', 12))), [
      btn('Edit', { iconName: 'edit', onClick: () => siteForm(site, () => router()) }),
      btn('Delete', { iconName: 'trash', kind: 'danger', onClick: async () => { if (await deleteSite(site)) go('#/sites'); } }),
      btn('Start crawl', { kind: 'primary', iconName: 'play', href: `#/crawls?site=${site.id}&new=1` }),
    ]),
    tabs(tabList, ctx.params.tab || 'overview', (t) => replaceHash(`#/sites/${site.id}${t === 'overview' ? '' : `/${t}`}`), { label: 'Site workspace' }));
}

function siteOverviewTab(site, el, ctx) {
  const issuesEl = h('div');
  el.appendChild(h('div', { class: 'stack' },
    h('div', { class: 'grid g-3' },
      card({ title: 'Health score', body: h('div', { style: { display: 'grid', placeItems: 'center', padding: '8px 0' } },
        scoreRing(site.last_score, { size: 120, stroke: 11, title: 'HEO health score', caption: site.last_score == null ? 'Run a crawl to get a score.' : 'HEO’s own 0–100 score. Not a Google metric.', tip: 'HEO’s own score, not a Google metric' })) }),
      card({ title: 'Site details', cls: 'span-2', body: h('dl', { class: 'dl' },
        h('dt', null, 'URL'), h('dd', null, h('a', { href: site.url, target: '_blank', rel: 'noopener noreferrer' }, site.url)),
        h('dt', null, 'Host'), h('dd', null, site.host || fmt.host(site.url)),
        h('dt', null, 'Brand'), h('dd', null, site.brand || h('span', { class: 'faint' }, 'Not set — add one to track AI mentions')),
        h('dt', null, 'Competitors'), h('dd', null, chipList(site.competitors, 'neutral')),
        h('dt', null, 'Aliases'), h('dd', null, chipList(site.aliases, 'neutral')),
        h('dt', null, 'Added'), h('dd', null, fmt.date(site.created_at))) })),
    h('div', { class: 'grid g-2' },
      card({ title: 'Latest crawl issues', actions: site.last_crawl_id ? btn('Open crawl', { size: 'sm', kind: 'ghost', href: `#/crawls/${site.last_crawl_id}` }) : null, body: issuesEl }),
      card({ title: 'Quick checks for the home page', body: h('div', { class: 'stack-sm' },
        quickLink('analyze', 'Full page analysis', 'SEO, AEO and GEO scores', `#/analyze?url=${encodeURIComponent(site.url)}`),
        quickLink('aeo', 'AEO audit', 'Questions, answers and FAQ schema', `#/aeo?url=${encodeURIComponent(site.url)}`),
        quickLink('geo', 'GEO readiness', 'Signals generative engines look for', `#/geo?url=${encodeURIComponent(site.url)}`),
        quickLink('shield', 'AI crawler access', 'Which AI bots robots.txt allows', `#/llms?tab=access&url=${encodeURIComponent(site.url)}`)) }))));
  if (!site.last_crawl_id) {
    issuesEl.appendChild(empty({ iconName: 'crawl', title: 'Not crawled yet', text: 'Crawl the site to see issues by severity.', action: btn('Start crawl', { kind: 'primary', size: 'sm', iconName: 'play', onClick: async () => { const c = await quickCrawl(site.id); go(`#/crawls/${c.id}`); } }), compact: true }));
  } else {
    asyncSection(issuesEl, () => GET(`/crawls/${site.last_crawl_id}/findings`), (f) => {
      const total = SEVERITIES.reduce((a, k) => a + ((f.summary || {})[k] || 0), 0);
      return total ? donut(severitySegments(f.summary), { center: NF.format(total), centerSub: 'issues', linkFor: () => `#/sites/${site.id}/findings` })
        : empty({ iconName: 'checkCircle', title: 'No issues', text: 'The latest crawl found nothing to fix.', compact: true });
    });
  }
}

function quickLink(ic, title, sub, href) {
  return h('a', { href, class: 'row', style: { padding: '8px', borderRadius: '8px', color: 'inherit', textDecoration: 'none', flexWrap: 'nowrap' }, onmouseenter: (e) => { e.currentTarget.style.background = 'var(--hover)'; }, onmouseleave: (e) => { e.currentTarget.style.background = ''; } },
    h('span', { class: 'kpi-icon', style: { width: '32px', height: '32px', borderRadius: '9px', display: 'grid', placeItems: 'center', background: 'var(--accent-soft)', color: 'var(--accent-text)', flex: 'none' } }, icon(ic, 16)),
    h('div', { class: 'grow' }, h('div', { style: { fontWeight: 560 } }, title), h('div', { class: 'small muted' }, sub)),
    icon('chevron', 14));
}

function siteCrawlsTab(site, el, ctx) {
  const body = h('div');
  el.appendChild(card({ title: 'Crawls', actions: btn('Start crawl', { kind: 'primary', size: 'sm', iconName: 'play', href: `#/crawls?site=${site.id}&new=1` }), flush: true, body }));
  const load = () => asyncSection(body, () => GET(`/crawls${qs({ site_id: site.id })}`), (crawls) => crawls.length ? crawlsTable(crawls, { hideSite: true })
    : empty({ iconName: 'crawl', title: 'No crawls for this site', text: 'Start a crawl to audit every page.', compact: true }));
  load();
  ctx.on('crawl_done', debounce(() => { if (body.isConnected) load(); }, 600));
}

function siteFindingsTab(site, el) {
  if (!site.last_crawl_id) {
    el.appendChild(card({ body: empty({ iconName: 'alert', title: 'No findings yet', text: 'Findings come from crawls. Start one for this site.', action: btn('Start crawl', { kind: 'primary', iconName: 'play', href: `#/crawls?site=${site.id}&new=1` }) }) }));
    return;
  }
  const body = h('div');
  el.appendChild(card({ title: `Findings from crawl #${site.last_crawl_id}`, actions: btn('Open crawl', { size: 'sm', kind: 'ghost', href: `#/crawls/${site.last_crawl_id}` }), body }));
  asyncSection(body, () => GET(`/crawls/${site.last_crawl_id}/findings`), (f) => findingsView(f.items));
}

function siteVisibilityTab(site, el) {
  const body = h('div');
  el.appendChild(card({ title: 'AI visibility runs', sub: 'How often AI assistants mention and cite this site', actions: btn('New run', { kind: 'primary', size: 'sm', iconName: 'visibility', href: `#/visibility?site=${site.id}` }), flush: true, body }));
  asyncSection(body, () => GET(`/visibility/runs${qs({ site_id: site.id })}`), (runs) => runs.length ? visibilityRunsTable(runs)
    : empty({ iconName: 'visibility', title: 'No runs yet', text: 'Save a few prompts and run them against your AI providers.', action: btn('Set up AI visibility', { kind: 'primary', size: 'sm', href: `#/visibility?site=${site.id}` }), compact: true }));
}

/* -------------------------------------------------------------------------
 * 7.3 Crawler
 * ------------------------------------------------------------------------- */

function crawlsTable(crawls, { filter = true, hideSite = false, compact = false } = {}) {
  const cols = [
    { key: 'id', label: 'Crawl', defaultDir: 'desc', render: (r) => h('a', { href: `#/crawls/${r.id}`, class: 'cell-main' }, `#${r.id}`) },
    hideSite ? null : { key: 'site_id', label: 'Site', value: (r) => store.siteLabel(r.site_id), render: (r) => h('div', null, h('div', { class: 'cell-main' }, store.siteLabel(r.site_id)), compact ? null : h('div', { class: 'cell-sub ellipsis', style: { maxWidth: '280px' } }, r.start_url)) },
    { key: 'status', label: 'Status', render: (r) => statusBadge(r.status) },
    { key: 'pages_done', label: 'Pages', align: 'right', defaultDir: 'desc', render: (r) => NF.format(r.pages_done || 0) },
    compact ? null : { key: 'errors', label: 'Errors', align: 'right', defaultDir: 'desc', render: (r) => (r.errors ? h('span', { style: { color: 'var(--bad)' } }, NF.format(r.errors)) : '0') },
    { key: 'score', label: 'Health score', align: 'right', defaultDir: 'desc', render: (r) => scoreCell(r.score) },
    { key: 'started_at', label: 'Started', defaultDir: 'desc', render: (r) => fmt.time(r.started_at) },
    compact ? null : { key: 'duration', label: 'Duration', sortable: false, filter: false, render: (r) => fmt.duration(r.started_at, r.finished_at) },
  ].filter(Boolean);
  return dataTable(cols, crawls, { filter, filterPlaceholder: 'Filter crawls…', onRowClick: (r) => go(`#/crawls/${r.id}`), initialSort: { key: 'id', dir: 'desc' }, pageSize: compact ? 8 : 50, label: 'Crawls' });
}

/** A live progress card for a running crawl; call .update(evt) with crawl_progress events. */
function liveCrawlCard(crawl, { onCancel, showLink = true } = {}) {
  const maxPages = (crawl.settings && crawl.settings.max_pages) || null;
  const state = { pages_done: crawl.pages_done || 0, queued: crawl.queued || 0, errors: crawl.errors || 0, status: crawl.status };
  const bar = progressBar(null, { label: `Crawl #${crawl.id} progress` });
  const stats = h('div', { class: 'live-stats', 'aria-live': 'polite' });
  const statusEl = h('span');
  const elapsed = h('span');
  function fraction() {
    if (state.status === 'queued') return null;
    if (state.status === 'done') return 1;
    const known = state.pages_done + state.queued;
    const total = maxPages ? Math.min(maxPages, known) : known;
    return total > 0 ? state.pages_done / total : null;
  }
  function render() {
    mount(statusEl, statusBadge(state.status));
    bar.set(fraction());
    mount(stats,
      h('span', null, h('b', null, NF.format(state.pages_done)), ' pages done'),
      h('span', null, h('b', null, NF.format(state.queued)), ' queued'),
      h('span', null, h('b', { style: state.errors ? { color: 'var(--bad)' } : null }, NF.format(state.errors)), ' errors'),
      maxPages ? h('span', null, 'limit ', h('b', null, NF.format(maxPages))) : null,
      elapsed);
    elapsed.textContent = crawl.started_at ? `running ${fmt.duration(crawl.started_at)}` : '';
  }
  const el = h('div', { class: 'card live-card' },
    h('div', { class: 'row-between' },
      h('div', { class: 'row' }, h('strong', null, `Crawl #${crawl.id}`), h('span', { class: 'muted ellipsis', style: { maxWidth: '360px' } }, crawl.start_url), statusEl),
      h('div', { class: 'row' },
        showLink ? btn('View', { size: 'sm', href: `#/crawls/${crawl.id}` }) : null,
        btn('Pause', { size: 'sm', iconName: 'stop', onClick: async () => {
          try { await POST(`/crawls/${crawl.id}/pause`); toast(`Pausing crawl #${crawl.id}. You can resume it any time, even after closing HEO.`, { type: 'info', timeout: 5000 }); if (onCancel) onCancel(); } catch (err) { toast(err.message, { type: 'error' }); }
        } }),
        btn('Cancel', { size: 'sm', kind: 'danger', iconName: 'stop', onClick: async () => {
          if (!(await confirmDialog(`Stop crawl #${crawl.id}? Pages crawled so far are kept.`, { title: 'Cancel crawl?', confirm: 'Stop crawl' }))) return;
          await POST(`/crawls/${crawl.id}/cancel`);
          toast(`Cancelling crawl #${crawl.id}`, { type: 'info' });
          if (onCancel) onCancel();
        } }))),
    bar, stats);
  el.update = (ev) => { Object.assign(state, { pages_done: ev.pages_done ?? state.pages_done, queued: ev.queued ?? state.queued, errors: ev.errors ?? state.errors, status: ev.status || state.status }); render(); };
  el.tick = () => { elapsed.textContent = crawl.started_at ? `running ${fmt.duration(crawl.started_at)}` : ''; };
  render();
  return el;
}

async function crawlForm(preset = {}, onStarted) {
  const [sites, settings] = await Promise.all([store.getSites(), GET('/settings').catch(() => ({}))]);
  if (!sites.length) {
    return empty({ iconName: 'sites', title: 'Add a site to crawl', text: 'The crawler starts from a site’s home page.', action: btn('Add site', { kind: 'primary', iconName: 'plus', href: '#/sites?new=1' }), compact: true });
  }
  const want = Number(preset.site) || store.lastSite();
  const siteSel = siteSelect(sites, sites.find((x) => x.id === want) ? want : sites[0].id);
  const maxPages = input({ type: 'number', min: 1, max: 1000000, value: 500, inputmode: 'numeric' });
  const depth = input({ type: 'number', min: 0, max: 100, value: 10, inputmode: 'numeric' });
  const conc = input({ type: 'number', min: 1, max: 64, value: 8, inputmode: 'numeric' });
  const delay = input({ type: 'number', min: 0, max: 60000, value: 0, step: 50, inputmode: 'numeric' });
  const robots = switchEl('Respect robots.txt', true);
  const priv = switchEl('Allow private network addresses', !!settings.allow_private_default);
  const ua = input({ placeholder: settings.user_agent || 'Default HEO user agent' });
  const form = h('form', { class: 'stack', onsubmit: (e) => { e.preventDefault(); runBusy(submit, start); } },
    field('Site', siteSel),
    h('div', { class: 'grid g-2' },
      field('Max pages', maxPages), field('Max depth', depth),
      field('Concurrency', conc, { hint: 'Parallel requests' }), field('Delay (ms)', delay, { hint: 'Between requests' })),
    h('div', { class: 'stack-sm' }, robots, priv,
      h('div', { class: 'hint small muted' }, 'Private addresses (localhost, 10.x, 192.168.x) are blocked unless you allow them, so a crawl cannot reach your internal network by accident.')),
    field('User agent', ua, { hint: 'Optional. Leave empty to use the default.' }));
  const submit = h('button', { class: 'btn primary', type: 'submit' }, icon('play', 15), 'Start crawl');
  form.appendChild(h('div', { class: 'form-actions', style: { marginTop: '0' } }, submit));
  async function start() {
    const num = (el, def) => { const v = parseInt(el.value, 10); return Number.isFinite(v) ? v : def; };
    const body = {
      site_id: Number(siteSel.value), max_pages: num(maxPages, 500), max_depth: num(depth, 10), concurrency: num(conc, 8), delay_ms: num(delay, 0),
      respect_robots: robots.input.checked, allow_private: priv.input.checked,
    };
    if (ua.value.trim()) body.user_agent = ua.value.trim();
    const c = await POST('/crawls', body);
    store.setLastSite(body.site_id);
    toast(`Crawl #${c.id} started`, { type: 'success', action: { label: 'View', run: () => go(`#/crawls/${c.id}`) } });
    if (onStarted) onStarted(c);
  }
  if (preset.focus) setTimeout(() => siteSel.focus(), 50);
  return form;
}

async function pageCrawls(ctx) {
  const root = ctx.root;
  append(root, pageHead('Crawler', 'Crawl a site and run the technical, content, schema and AI-readiness audit on every page.'));
  const activeEl = h('div', { class: 'stack' });
  const listEl = h('div');
  const formEl = h('div');
  root.appendChild(h('div', { class: 'grid g-main-side', style: { alignItems: 'start' } },
    h('div', { class: 'stack' },
      h('div', { id: 'activeCrawls' }, activeEl),
      card({ title: 'All crawls', actions: btn('', { size: 'sm', kind: 'ghost', iconName: 'refresh', title: 'Refresh crawls', onClick: () => load() }), flush: true, body: listEl })),
    card({ title: 'Start a crawl', body: formEl, cls: 'sticky-form' })));

  const live = new Map();
  let crawls = [];
  async function load() {
    try {
      [crawls] = await Promise.all([GET('/crawls'), store.getSites()]);
    } catch (err) { mount(listEl, errorBox(err, load)); return; }
    const active = crawls.filter((c) => c.status === 'running' || c.status === 'queued');
    live.clear();
    clear(activeEl);
    if (active.length) {
      activeEl.appendChild(h('h2', { class: 'visually-hidden' }, 'Active crawls'));
      for (const c of active) { const lc = liveCrawlCard(c, { onCancel: load }); live.set(c.id, lc); activeEl.appendChild(lc); }
    }
    mount(listEl, crawls.length ? crawlsTable(crawls) : empty({ iconName: 'crawl', title: 'No crawls yet', text: 'Pick a site and press Start crawl. Progress shows here live.', compact: true }));
  }
  mount(listEl, loading());
  mount(formEl, loading(4));
  await load();
  crawlForm({ site: ctx.query.site, focus: !!ctx.query.new }, () => load()).then((f) => mount(formEl, f)).catch((err) => mount(formEl, errorBox(err)));
  if (ctx.query.new || ctx.query.site) replaceHash('#/crawls');

  const reload = debounce(() => { if (ctx.alive()) load(); }, 400);
  ctx.on('crawl_progress', (ev) => {
    const lc = live.get(ev.crawl_id);
    if (lc) {
      lc.update(ev);
      if (ev.status && ev.status !== 'running' && ev.status !== 'queued') reload();
    } else reload();
  });
  ctx.on('crawl_done', reload);
  ctx.interval(() => live.forEach((lc) => lc.tick()), 1000);
}

/* Crawl detail */
async function pageCrawlDetail(ctx) {
  const id = Number(ctx.params.id);
  const root = ctx.root;
  ctx.crumbs([{ label: 'Crawler', href: '#/crawls' }, { label: `Crawl #${id}` }]);
  let tab = ctx.params.tab || 'findings';
  let liveCard = null;

  const load = async () => {
    mount(root, loading(4));
    let crawl; let findings;
    try {
      [crawl, findings] = await Promise.all([GET(`/crawls/${id}`), GET(`/crawls/${id}/findings`).catch(() => ({ summary: {}, items: [] })), store.getSites()]);
    } catch (err) {
      mount(root, pageHead(`Crawl #${id}`), err.status === 404 ? card({ body: empty({ iconName: 'crawl', title: 'Crawl not found', action: btn('All crawls', { href: '#/crawls', kind: 'primary' }) }) }) : errorBox(err, load));
      return;
    }
    const running = crawl.status === 'running' || crawl.status === 'queued';
    const site = store.siteById(crawl.site_id);
    ctx.crumbs([{ label: 'Crawler', href: '#/crawls' }, ...(site ? [{ label: site.name || site.host, href: `#/sites/${site.id}` }] : []), { label: `Crawl #${id}` }]);
    const reportBtn = (fmtName, label) => btn(label, { size: 'sm', iconName: 'download', onClick: () => downloadFile(`/crawls/${id}/report?format=${fmtName}`, `heo-crawl-${id}.${fmtName === 'md' ? 'md' : fmtName}`) });
    const total = SEVERITIES.reduce((a, k) => a + ((findings.summary || {})[k] || 0), 0);
    liveCard = running ? liveCrawlCard(crawl, { showLink: false, onCancel: () => setTimeout(load, 600) }) : (crawl.status === 'paused' || crawl.status === 'pausing') ? alertBox('warn', `Crawl #${id} is ${crawl.status}`, `${NF.format(crawl.pages_done || 0)} pages crawled, ${NF.format(crawl.queued || 0)} URLs waiting. Findings appear when the crawl finishes.`,
      h('div', { class: 'row mt-8' }, btn('Resume', { kind: 'primary', size: 'sm', iconName: 'play', onClick: async () => { await POST(`/crawls/${id}/resume`); toast('Resuming', { type: 'info' }); setTimeout(load, 500); } }),
        btn('Finish with what we have', { size: 'sm', onClick: async () => { await POST(`/crawls/${id}/cancel`); toast('Running the audit on the pages crawled so far', { type: 'info' }); setTimeout(load, 1500); } }))) : null;
    const st = crawl.settings || {};
    mount(root,
      pageHead(`Crawl #${id}`, h('span', null, site ? h('a', { href: `#/sites/${site.id}` }, site.name || site.host) : null, site ? ' · ' : '', crawl.start_url), [
        reportBtn('html', 'HTML'), reportBtn('pdf', 'PDF'), reportBtn('xlsx', 'Excel'), reportBtn('md', 'Markdown'), reportBtn('json', 'JSON'), reportBtn('csv', 'CSV'),
        btn('Compare', { size: 'sm', iconName: 'layers', href: `#/compare?after=${id}` }),
        !running ? btn('Crawl again', { kind: 'primary', iconName: 'refresh', onClick: async () => {
          const body = { site_id: crawl.site_id };
          for (const k of ['max_pages', 'max_depth', 'concurrency', 'delay_ms', 'respect_robots', 'allow_private', 'user_agent']) if (st[k] != null) body[k] = st[k];
          const c = await POST('/crawls', body);
          toast(`Crawl #${c.id} started`, { type: 'success' });
          go(`#/crawls/${c.id}`);
        } }) : null,
      ]),
      crawl.status === 'failed' ? h('div', { style: { marginBottom: '16px' } }, alertBox('error', 'This crawl failed', crawl.error || 'No error message was recorded.')) : null,
      liveCard ? h('div', { style: { marginBottom: '16px' } }, liveCard) : null,
      h('div', { class: 'grid g-3', style: { marginBottom: '16px' } },
        card({ title: 'HEO health score', body: h('div', { style: { display: 'grid', placeItems: 'center' } },
          scoreRing(crawl.score, { size: 112, stroke: 10, caption: crawl.score == null ? (running ? 'Calculated when the crawl finishes.' : 'No score for this crawl.') : 'HEO’s own 0–100 score. Not a Google metric.', tip: 'HEO’s own score, not a Google metric' })) }),
        card({ title: 'Crawl', body: h('dl', { class: 'dl' },
          h('dt', null, 'Status'), h('dd', null, statusBadge(crawl.status)),
          h('dt', null, 'Pages'), h('dd', { class: 'num' }, NF.format(crawl.pages_done || 0)),
          h('dt', null, 'Errors'), h('dd', { class: 'num' }, NF.format(crawl.errors || 0)),
          h('dt', null, 'Started'), h('dd', null, fmt.date(crawl.started_at)),
          h('dt', null, 'Duration'), h('dd', null, fmt.duration(crawl.started_at, crawl.finished_at) || '—'),
          h('dt', null, 'Settings'), h('dd', { class: 'small muted' }, [
            st.max_pages != null ? `${st.max_pages} pages` : null, st.max_depth != null ? `depth ${st.max_depth}` : null,
            st.concurrency != null ? `${st.concurrency} parallel` : null, st.delay_ms ? `${st.delay_ms} ms delay` : null,
            st.respect_robots === false ? 'ignores robots.txt' : (st.respect_robots ? 'respects robots.txt' : null),
            st.allow_private ? 'private allowed' : null].filter(Boolean).join(' · ') || 'Defaults')) }),
        card({ title: 'Issues', body: total ? donut(severitySegments(findings.summary), { size: 128, stroke: 16, center: NF.format(total), centerSub: 'issues' })
          : empty({ iconName: running ? 'crawl' : 'checkCircle', title: running ? 'Audit in progress' : 'No issues', compact: true }) })),
      tabs([
        { id: 'findings', label: 'Findings', count: findings.items ? findings.items.length : 0, render: (el) => el.appendChild(findingsView(findings.items, { emptyText: running ? 'Findings appear as the audit runs.' : 'This crawl found nothing to fix.' })) },
        { id: 'pages', label: 'Pages', count: crawl.pages_done || 0, render: (el) => crawlPagesTab(id, el) },
      ], tab, (t) => { tab = t; replaceHash(`#/crawls/${id}/${t}`); }, { label: 'Crawl results' }));
  };
  await load();
  ctx.on('crawl_progress', (ev) => { if (ev.crawl_id === id && liveCard) { liveCard.update(ev); } });
  ctx.on('crawl_done', (ev) => { if (ev.crawl_id === id && ctx.alive()) { toast(`Crawl #${id} finished`, { type: 'success' }); load(); } });
  ctx.interval(() => { if (liveCard) liveCard.tick(); }, 1000);
}

function crawlPagesTab(crawlId, el) {
  const LIMIT = 50;
  let offset = 0;
  let q = '';
  const search = input({ type: 'search', placeholder: 'Search URL or title…', 'aria-label': 'Search pages', 'data-search': '', style: { maxWidth: '320px' } });
  const info = h('span', { class: 'small muted', 'aria-live': 'polite' });
  const prev = btn('Previous', { size: 'sm', onClick: () => { offset = Math.max(0, offset - LIMIT); load(); } });
  const next = btn('Next', { size: 'sm', onClick: () => { offset += LIMIT; load(); } });
  const body = h('div');
  el.appendChild(card({ flush: true, body: h('div', null,
    h('div', { class: 'table-tools' }, search, h('span', { style: { marginLeft: 'auto' } }, info), prev, next), body) }));
  search.addEventListener('input', debounce(() => { q = search.value.trim(); offset = 0; load(); }, 250));
  async function load() {
    mount(body, loading(5));
    let res;
    try { res = await GET(`/crawls/${crawlId}/pages${qs({ limit: LIMIT, offset, q })}`); } catch (err) { mount(body, errorBox(err, load)); return; }
    const total = res.total || 0;
    info.textContent = total ? `${NF.format(offset + 1)}–${NF.format(Math.min(offset + LIMIT, total))} of ${NF.format(total)}` : '';
    prev.disabled = offset === 0;
    next.disabled = offset + LIMIT >= total;
    mount(body, dataTable([
      { key: 'url', label: 'Page', render: (p) => h('div', { class: 'break' }, h('div', { class: 'cell-main ellipsis', style: { maxWidth: '460px' }, title: p.url }, pathOf(p.url)), h('div', { class: 'cell-sub ellipsis', style: { maxWidth: '460px' } }, p.title || h('span', { class: 'faint' }, 'No title'))), cls: 'url' },
      { key: 'status', label: 'Status', align: 'right', render: (p) => httpBadge(p.status) },
      { key: 'depth', label: 'Depth', align: 'right' },
      { key: 'indexable', label: 'Indexable', render: (p) => boolBadge(p.indexable) },
      { key: 'word_count', label: 'Words', align: 'right', defaultDir: 'desc', render: (p) => fmt.num(p.word_count) },
      { key: 'inlinks', label: 'Inlinks', align: 'right', defaultDir: 'desc', render: (p) => fmt.num(p.inlinks) },
      { key: 'load_ms', label: 'Load', align: 'right', defaultDir: 'desc', render: (p) => fmt.ms(p.load_ms) },
    ], res.items || [], { filter: false, pageSize: LIMIT, onRowClick: (p) => pageDetailModal(p), emptyView: empty({ iconName: 'pages', title: q ? 'No pages match' : 'No pages yet', compact: true }), label: 'Crawled pages' }));
  }
  load();
}

function pathOf(url) { try { const u = new URL(url); return (u.pathname + u.search) || '/'; } catch { return url; } }
function httpBadge(code) {
  if (code == null) return na('No response');
  const cls = code >= 500 ? 'bad' : code >= 400 ? 'bad' : code >= 300 ? 'warn' : code >= 200 ? 'ok' : '';
  return badge(String(code), cls);
}

function pageDetailModal(p) {
  const row = (k, v) => [h('dt', null, k), h('dd', null, v == null || v === '' ? h('span', { class: 'faint' }, 'None') : v)];
  const body = h('div', { class: 'stack' },
    h('dl', { class: 'dl' },
      row('URL', h('a', { href: p.url, target: '_blank', rel: 'noopener noreferrer', class: 'break' }, p.url)),
      p.final_url && p.final_url !== p.url ? row('Final URL', h('span', { class: 'break' }, p.final_url)) : null,
      row('Status', httpBadge(p.status)),
      row('Title', p.title),
      row('Meta description', p.meta_description),
      row('H1', p.h1 && p.h1.length ? chipList(p.h1, 'neutral') : null),
      row('Canonical', p.canonical),
      row('Robots meta', p.robots_meta),
      row('Indexable', boolBadge(p.indexable)),
      row('In sitemap', boolBadge(p.in_sitemap)),
      row('Language', p.lang),
      row('Content type', p.content_type),
      row('Size', fmt.bytes(p.bytes)),
      row('Load time', fmt.ms(p.load_ms)),
      row('Depth', p.depth),
      row('Words', fmt.num(p.word_count)),
      row('Links', `${fmt.num(p.inlinks)} in · ${p.outlinks_internal ?? '—'} internal out · ${p.outlinks_external ?? '—'} external out`),
      row('Images', `${p.images ?? '—'} (${p.images_missing_alt ?? '—'} missing alt)`),
      row('Schema types', p.schema_types && p.schema_types.length ? chipList(p.schema_types) : null),
      row('Open Graph', p.og && (p.og.title || p.og.description || p.og.image) ? h('div', { class: 'small' }, p.og.title ? h('div', null, h('b', null, 'Title: '), p.og.title) : null, p.og.description ? h('div', null, h('b', null, 'Description: '), p.og.description) : null, p.og.image ? h('div', { class: 'break' }, h('b', null, 'Image: '), p.og.image) : null) : null)),
    p.redirect_chain && p.redirect_chain.length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, 'Redirect chain'),
      h('ol', { class: 'small', style: { margin: 0, paddingLeft: '20px' } }, p.redirect_chain.map((r) => h('li', null, httpBadge(r.status), ' ', h('span', { class: 'break' }, r.url))))) : null,
    p.hreflang && p.hreflang.length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, 'hreflang'),
      h('ul', { class: 'small', style: { margin: 0, paddingLeft: '20px' } }, p.hreflang.map((x) => h('li', null, h('b', null, x.lang), ' → ', h('span', { class: 'break' }, x.url))))) : null);
  const m = modal({ title: pathOf(p.url), body, wide: true, actions: [
    btn('Analyze this page', { iconName: 'analyze', onClick: () => { m.close(); go(`#/analyze?url=${encodeURIComponent(p.url)}`); } }),
    btn('Close', { kind: 'primary', onClick: () => m.close() }),
  ] });
}

/* -------------------------------------------------------------------------
 * Shared: URL tool form (Analyzer, AEO, GEO, AI access)
 * ------------------------------------------------------------------------- */

/**
 * Renders a URL form + result area. run(url, extras) returns data; render(data) returns a node.
 * Keeps ?url= in the address so results can be bookmarked and re-run.
 */
function urlTool(ctx, { route, button = 'Analyze', placeholder = 'https://example.com/page', run, render, extras, busyText = 'Fetching and analysing the page…', intro }) {
  const inp = input({ type: 'url', placeholder, 'aria-label': 'Page URL', class: 'input input-lg', 'data-search': '', value: ctx.query.url || '' });
  const submit = h('button', { class: 'btn primary', type: 'submit', style: { height: '40px' } }, icon('search', 15), button);
  const result = h('div', { class: 'mt-16' });
  const extraEls = extras ? extras() : null;
  const form = h('form', { class: 'stack-sm', onsubmit: (e) => { e.preventDefault(); runBusy(submit, go1); } },
    h('div', { class: 'inline-form' }, inp, submit),
    extraEls ? h('div', { class: 'row' }, extraEls.nodes) : null);
  async function go1() {
    const url = normalizeUrl(inp.value);
    if (!validUrl(url)) { toast('Enter a full web address, for example https://example.com', { type: 'error' }); inp.focus(); return; }
    inp.value = url;
    if (route) replaceHash(`${route}${route.includes('?') ? '&' : '?'}url=${encodeURIComponent(url)}`);
    mount(result, card({ body: h('div', { class: 'row', style: { padding: '24px', justifyContent: 'center' } }, h('span', { class: 'spinner' }), h('span', { class: 'muted' }, busyText)) }));
    try {
      const data = await run(url, extraEls ? extraEls.values() : {});
      mount(result, render(data, url));
    } catch (err) {
      mount(result, errorBox(err, () => runBusy(submit, go1)));
    }
  }
  if (!ctx.query.url && intro) mount(result, intro);
  if (ctx.query.url) setTimeout(() => runBusy(submit, go1), 0);
  else setTimeout(() => inp.focus(), 0);
  return h('div', null, card({ body: form }), result);
}

function privateToggle() {
  const sw = checkbox('Allow private network addresses', false);
  return { nodes: [sw, h('span', { class: 'small muted' }, 'Needed for localhost or intranet pages.')], values: () => ({ allow_private: sw.input.checked }) };
}

function introCard(iconName, title, text, bullets) {
  return card({ body: h('div', { class: 'empty', style: { padding: '32px 16px' } },
    h('div', { class: 'empty-icon' }, icon(iconName, 22)), h('h3', null, title), h('p', null, text),
    bullets ? h('div', { class: 'chip-list', style: { justifyContent: 'center', marginTop: '8px' } }, bullets.map((b) => h('span', { class: 'chip static neutral' }, b))) : null) });
}

/* -------------------------------------------------------------------------
 * 7.4 Page Analyzer
 * ------------------------------------------------------------------------- */

function pageAnalyze(ctx) {
  append(ctx.root,
    pageHead('Page Analyzer', 'One URL, three lenses: classic SEO, answer engines (AEO) and generative AI search (GEO). No crawl needed.'),
    urlTool(ctx, {
      route: '#/analyze', button: 'Analyze', extras: privateToggle,
      run: (url, ex) => POST('/analyze/page', { url, ...(ex.allow_private ? { allow_private: true } : {}) }),
      render: analyzeResult,
      intro: introCard('analyze', 'Paste any URL to start', 'HEO fetches the page from this computer and checks it.', ['Titles & meta', 'Indexability', 'Headings', 'Schema', 'Questions & answers', 'AI crawler access', 'GEO signals']),
    }));
}

function analyzeResult(r) {
  const p = r.page || {};
  const seoF = (r.seo && r.seo.findings) || [];
  const aeoF = (r.aeo && r.aeo.findings) || [];
  const geoF = (r.geo && r.geo.findings) || [];
  const lenNote = (txt, lo, hi) => {
    if (!txt) return h('span', { class: 'faint' }, 'Missing');
    const n = txt.length;
    return h('span', null, txt, ' ', badge(`${n} chars`, n < lo || n > hi ? 'warn' : 'ok', `Common guidance: ${lo}–${hi} characters`));
  };
  return h('div', { class: 'stack' },
    h('div', { class: 'grid g-4' },
      card({ body: h('div', { style: { display: 'grid', placeItems: 'center' } }, scoreRing(r.seo ? r.seo.score : null, { title: 'SEO', caption: `${fmt.plural(seoF.length, 'finding')}` })) }),
      card({ body: h('div', { style: { display: 'grid', placeItems: 'center' } }, scoreRing(r.aeo ? r.aeo.score : null, { title: 'AEO', caption: 'Answer engine readiness' })) }),
      card({ body: h('div', { style: { display: 'grid', placeItems: 'center' } }, scoreRing(r.geo ? r.geo.score : null, { title: 'GEO', caption: 'Generative engine readiness' })) }),
      card({ title: 'Response', body: h('dl', { class: 'dl' },
        h('dt', null, 'HTTP'), h('dd', null, httpBadge(r.status)),
        h('dt', null, 'Load'), h('dd', null, fmt.ms(r.load_ms)),
        h('dt', null, 'Indexable'), h('dd', null, p.indexable == null ? na('Unknown') : boolBadge(p.indexable)),
        h('dt', null, 'Words'), h('dd', null, fmt.num(p.word_count))) })),
    h('p', { class: 'small muted', style: { margin: 0 } }, 'Scores are HEO’s own 0–100 scores, not Google metrics.'),
    card({ title: 'Page summary', sub: r.url, body: h('dl', { class: 'dl' },
      h('dt', null, 'Title'), h('dd', null, lenNote(p.title, 30, 60)),
      h('dt', null, 'Meta description'), h('dd', null, lenNote(p.meta_description, 70, 160)),
      h('dt', null, 'H1'), h('dd', null, p.h1 && p.h1.length ? chipList(p.h1, 'neutral') : h('span', { class: 'faint' }, 'Missing')),
      h('dt', null, 'Canonical'), h('dd', null, p.canonical || h('span', { class: 'faint' }, 'None')),
      h('dt', null, 'Robots meta'), h('dd', null, p.robots_meta || h('span', { class: 'faint' }, 'None')),
      h('dt', null, 'Language'), h('dd', null, p.lang || h('span', { class: 'faint' }, 'Not declared')),
      h('dt', null, 'Schema types'), h('dd', null, p.schema_types && p.schema_types.length ? chipList(p.schema_types) : h('span', { class: 'faint' }, 'None')),
      h('dt', null, 'Images'), h('dd', null, p.images != null ? `${p.images} (${p.images_missing_alt || 0} missing alt text)` : na('Not measured'))) }),
    tabs([
      { id: 'seo', label: 'SEO findings', count: seoF.length, render: (el) => el.appendChild(findingsView(seoF)) },
      { id: 'aeo', label: 'AEO', count: aeoF.length, render: (el) => el.appendChild(r.aeo ? aeoReportView(r.aeo, { compact: true }) : empty({ title: 'No AEO report', compact: true })) },
      { id: 'geo', label: 'GEO', count: geoF.length, render: (el) => el.appendChild(r.geo ? geoReportView(r.geo, { compact: true }) : empty({ title: 'No GEO report', compact: true })) },
    ], 'seo', null, { label: 'Analysis' }));
}

/* -------------------------------------------------------------------------
 * 7.5 AEO
 * ------------------------------------------------------------------------- */

function pageAeo(ctx) {
  append(ctx.root,
    pageHead('AEO — Answer Engine Optimisation', 'Can answer engines lift a clear answer from your page? HEO finds the questions you answer, how long the answers are, and builds FAQ markup for you.'),
    urlTool(ctx, {
      route: '#/aeo', button: 'Audit', run: (url) => POST('/aeo/audit', { url }), render: (r) => aeoReportView(r),
      intro: introCard('aeo', 'Audit a page for answer engines', 'Use a page that answers questions: a guide, FAQ, product or help page.', ['Question headings', 'Direct answers', 'FAQ / HowTo schema', 'Lists & tables', 'Readability']),
    }));
}

function aeoReportView(r, { compact = false } = {}) {
  const qsList = r.questions || [];
  const yes = (v) => (v ? badge('Yes', 'ok') : badge('No', 'warn'));
  const jsonld = r.faq_jsonld ? (typeof r.faq_jsonld === 'string' ? r.faq_jsonld : pretty(r.faq_jsonld)) : null;
  return h('div', { class: 'stack' },
    h('div', { class: 'grid g-3' },
      compact ? null : card({ body: h('div', { style: { display: 'grid', placeItems: 'center' } }, scoreRing(r.score, { title: 'AEO score', caption: 'HEO’s own 0–100 score' })) }),
      card({ title: 'Answer formats', cls: compact ? 'span-2' : '', body: h('dl', { class: 'dl' },
        h('dt', null, 'FAQ schema'), h('dd', null, yes(r.has_faq_schema)),
        h('dt', null, 'HowTo schema'), h('dd', null, yes(r.has_howto_schema)),
        h('dt', null, 'Lists'), h('dd', { class: 'num' }, fmt.num(r.lists)),
        h('dt', null, 'Tables'), h('dd', { class: 'num' }, fmt.num(r.tables)),
        h('dt', null, 'Definitions'), h('dd', { class: 'num' }, fmt.num(r.definitions))) }),
      card({ title: 'Readability', body: r.readability ? h('div', { class: 'stack-sm' },
        h('div', { class: 'kpi-value' }, r.readability.flesch != null ? String(Math.round(r.readability.flesch)) : na('Not enough text')),
        h('div', { class: 'muted' }, 'Flesch reading ease', r.readability.grade_label ? ` · ${r.readability.grade_label}` : '')) : na('Not measured') })),
    card({ title: 'Questions on this page', sub: 'Answers of roughly 40–60 words are the easiest for answer engines to quote.', flush: true,
      body: qsList.length ? dataTable([
        { key: 'question', label: 'Question', render: (q) => h('span', { class: 'cell-main' }, q.question) },
        { key: 'answer', label: 'Answer found', render: (q) => q.answer ? clampText(q.answer) : h('span', { class: 'badge warn' }, 'No direct answer') },
        { key: 'answer_words', label: 'Words', align: 'right', render: (q) => (q.answer ? NF.format(q.answer_words || 0) : na('No answer found')) },
      ], qsList, { filterPlaceholder: 'Filter questions…', label: 'Questions' })
        : empty({ iconName: 'aeo', title: 'No questions found', text: 'Answer engines favour pages that ask a question in a heading and answer it right below. Try adding question-style H2s.', compact: true }) }),
    card({ title: 'FAQ markup (JSON-LD)', sub: jsonld ? 'Paste this into the page’s <head> or before </body>.' : null,
      body: jsonld ? h('div', { class: 'stack-sm' },
        codeBlock(jsonld, { label: 'application/ld+json', filename: 'faq.jsonld' }),
        h('div', { class: 'row' }, btn('Copy as <script> tag', { size: 'sm', iconName: 'copy', onClick: () => copyText(`<script type="application/ld+json">\n${jsonld}\n</script>`) })))
        : empty({ iconName: 'schema', title: 'Nothing to generate', text: r.has_faq_schema ? 'This page already has FAQ markup.' : 'HEO needs questions with answers on the page to build FAQ markup.', compact: true }) }),
    card({ title: 'AEO findings', body: findingsView(r.findings || []) }));
}

function clampText(text) {
  const el = h('div', { class: 'clamp', tabindex: '0', role: 'button', 'aria-expanded': 'false', title: 'Click to expand' }, text);
  const toggle = () => { const open = el.classList.toggle('open'); el.setAttribute('aria-expanded', String(open)); };
  el.addEventListener('click', toggle);
  el.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggle(); } });
  return el;
}

/* -------------------------------------------------------------------------
 * 7.6 GEO
 * ------------------------------------------------------------------------- */

function pageGeo(ctx) {
  append(ctx.root,
    pageHead('GEO — Generative Engine Optimisation', 'Is the page ready to be read, trusted and cited by AI assistants? Signals checklist plus who may crawl it.'),
    urlTool(ctx, {
      route: '#/geo', button: 'Check', run: (url) => POST('/geo/readiness', { url }), render: (r) => geoReportView(r),
      intro: introCard('geo', 'Check GEO readiness', 'HEO looks for the signals generative engines use to read and cite a page, and which AI crawlers your robots.txt lets in.', ['Server-rendered text', 'Clear authorship', 'Structured data', 'llms.txt', 'AI crawler rules']),
    }));
}

function geoReportView(r, { compact = false } = {}) {
  const signals = r.signals || [];
  const okCount = signals.filter((x) => x.ok).length;
  return h('div', { class: 'stack' },
    h('div', { class: compact ? 'stack' : 'grid g-main-side', style: { alignItems: 'start' } },
      card({ title: 'Readiness signals', sub: signals.length ? `${okCount} of ${signals.length} in place` : null,
        body: signals.length ? h('ul', { class: 'check-list' }, signals.map((sg) => h('li', null,
          h('span', { class: `ci ${sg.ok ? 'ok' : 'no'}`, role: 'img', 'aria-label': sg.ok ? 'Passed' : 'Missing' }, icon(sg.ok ? 'check' : 'x', 13)),
          h('div', null, h('div', { style: { fontWeight: 560 } }, sg.name), sg.detail ? h('div', { class: 'small muted' }, sg.detail) : null))))
          : empty({ title: 'No signals returned', compact: true }) }),
      compact ? null : card({ body: h('div', { style: { display: 'grid', placeItems: 'center', padding: '8px 0' } }, scoreRing(r.score, { size: 120, stroke: 11, title: 'GEO score', caption: 'HEO’s own 0–100 score' })) })),
    r.ai_access ? card({ title: 'AI access matrix', sub: 'Which AI crawlers your robots.txt allows', flush: true, body: aiAccessView(r.ai_access) }) : null,
    card({ title: 'GEO findings', body: findingsView(r.findings || []) }));
}

function aiAccessView(a) {
  const found = (v, label, href) => h('span', { class: `badge ${v ? 'ok' : 'warn'}` }, icon(v ? 'check' : 'x', 11), href && v ? h('a', { href, target: '_blank', rel: 'noopener noreferrer', style: { color: 'inherit' } }, label) : label);
  const bots = a.bots || [];
  const allowed = bots.filter((b) => b.allowed).length;
  const llmsUrl = (() => { try { return new URL('/llms.txt', a.robots_url).href; } catch { return null; } })();
  return h('div', null,
    h('div', { class: 'row', style: { padding: '0 16px 12px' } },
      found(a.robots_found, 'robots.txt', a.robots_url), found(a.llms_txt_found, 'llms.txt', llmsUrl), found(a.llms_full_found, 'llms-full.txt'),
      a.content_signal ? h('span', { class: 'badge accent', title: 'Content-Signal directive in robots.txt' }, `Content-Signal: ${a.content_signal}`) : null,
      bots.length ? h('span', { class: 'small muted', style: { marginLeft: 'auto' } }, `${allowed} of ${bots.length} bots allowed`) : null),
    bots.length ? dataTable([
      { key: 'bot', label: 'Bot', render: (b) => h('code', null, b.bot) },
      { key: 'owner', label: 'Owner' },
      { key: 'purpose', label: 'Purpose', render: (b) => h('span', { class: 'small' }, b.purpose) },
      { key: 'allowed', label: 'Access', render: (b) => (b.allowed ? badge('Allowed', 'ok') : badge('Blocked', 'bad')) },
      { key: 'rule', label: 'Matching rule', render: (b) => (b.rule ? h('code', { class: 'small' }, b.rule) : h('span', { class: 'faint small' }, 'No specific rule')) },
    ], bots, { filterPlaceholder: 'Filter bots…', label: 'AI crawler access' }) : empty({ title: 'No bots listed', compact: true }));
}

/* -------------------------------------------------------------------------
 * 7.7 AI Visibility
 * ------------------------------------------------------------------------- */

const PROMPT_CATEGORIES = ['best', 'comparison', 'alternatives', 'how-to', 'problem', 'brand', 'local', 'pricing', 'reviews'];

function visibilityRunsTable(runs) {
  return dataTable([
    { key: 'id', label: 'Run', defaultDir: 'desc', render: (r) => h('a', { class: 'cell-main', href: `#/visibility/${r.id}` }, `#${r.id}`) },
    { key: 'site_id', label: 'Site', value: (r) => store.siteLabel(r.site_id) },
    { key: 'status', label: 'Status', render: (r) => statusBadge(r.status) },
    { key: 'done', label: 'Progress', align: 'right', render: (r) => h('span', { 'data-run-progress': r.id, class: 'num' }, `${NF.format(r.done || 0)} / ${NF.format(r.total || 0)}`) },
    { key: 'created_at', label: 'Started', defaultDir: 'desc', render: (r) => fmt.time(r.created_at) },
    { key: 'finished_at', label: 'Duration', sortable: false, render: (r) => fmt.duration(r.created_at, r.finished_at) },
  ], runs, { filter: runs.length > 8, onRowClick: (r) => go(`#/visibility/${r.id}`), initialSort: { key: 'id', dir: 'desc' }, label: 'Visibility runs' });
}

async function pageVisibility(ctx) {
  append(ctx.root, pageHead('AI Visibility', 'Ask AI assistants the questions your customers ask, then measure how often they mention and cite you versus competitors.', [
    btn('AI providers', { iconName: 'providers', href: '#/providers' }),
  ]));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => visibilityWorkspace(siteId, body, ctx));
}

function visibilityWorkspace(siteId, body, ctx) {
  const promptsEl = h('div');
  const runEl = h('div');
  const runsEl = h('div');
  let prompts = [];
  mount(body, h('div', { class: 'stack' },
    h('div', { class: 'grid g-2', style: { alignItems: 'start' } },
      card({ title: 'Prompts', sub: 'Questions to ask AI assistants', actions: [
        btn('Suggest', { size: 'sm', iconName: 'sparkle', onClick: () => suggestPromptsDialog(siteId, loadPrompts) }),
        btn('Add', { size: 'sm', iconName: 'plus', onClick: () => addPromptsDialog(siteId, loadPrompts) })], flush: true, body: promptsEl }),
      card({ title: 'Run a check', sub: 'Each prompt × provider × sample is one AI request', body: runEl })),
    card({ title: 'Runs', flush: true, body: runsEl })));

  async function loadPrompts() {
    mount(promptsEl, loading());
    try { prompts = await GET(`/prompts${qs({ site_id: siteId })}`); } catch (err) { mount(promptsEl, errorBox(err, loadPrompts)); return; }
    mount(promptsEl, prompts.length ? dataTable([
      { key: 'text', label: 'Prompt', render: (p) => h('span', { class: 'break' }, p.text) },
      { key: 'category', label: 'Category', render: (p) => (p.category ? badge(p.category, 'outline') : '') },
      { key: 'del', label: '', sortable: false, filter: false, render: (p) => btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', title: 'Delete prompt', onClick: async () => { await DEL(`/prompts/${p.id}`); toast('Prompt deleted', { type: 'success' }); loadPrompts(); } }) },
    ], prompts, { filterPlaceholder: 'Filter prompts…', pageSize: 25, label: 'Prompts' })
      : empty({ iconName: 'aeo', title: 'No prompts yet', text: 'Let HEO suggest prompts from templates, or write your own.', action: btn('Suggest prompts', { kind: 'primary', size: 'sm', iconName: 'sparkle', onClick: () => suggestPromptsDialog(siteId, loadPrompts) }), compact: true }));
    renderRunForm();
  }

  async function renderRunForm() {
    mount(runEl, loading(3));
    let providers;
    try { providers = await store.getProviders(true); } catch (err) { mount(runEl, errorBox(err, renderRunForm)); return; }
    if (!providers.length) {
      mount(runEl, empty({ iconName: 'providers', title: 'Connect an AI provider', text: 'Add OpenAI, Anthropic, Gemini, Perplexity, OpenRouter or a local Ollama model first.', action: btn('Add provider', { kind: 'primary', size: 'sm', href: '#/providers' }), compact: true }));
      return;
    }
    if (!prompts.length) {
      mount(runEl, empty({ iconName: 'aeo', title: 'Add prompts first', text: 'A run asks each saved prompt to each provider you pick.', compact: true }));
      return;
    }
    const provBoxes = providers.map((p) => checkbox(h('span', null, p.name, ' ', h('span', { class: 'small muted' }, p.model), !p.has_key && p.kind !== 'ollama' ? h('span', { class: 'badge warn', style: { marginLeft: '6px' } }, 'no key') : null), true, { value: p.id }));
    const promptBoxes = prompts.map((p) => h('label', null, h('input', { type: 'checkbox', checked: true, value: p.id }), h('span', null, p.text)));
    const allToggle = checkbox('Select all', true);
    allToggle.input.addEventListener('change', () => promptBoxes.forEach((l) => { l.firstChild.checked = allToggle.input.checked; update(); }));
    const samples = input({ type: 'number', min: 1, max: 10, value: 1, style: { width: '96px' } });
    const estimate = h('div', { class: 'small muted', 'aria-live': 'polite' });
    function update() {
      const np = promptBoxes.filter((l) => l.firstChild.checked).length;
      const nv = provBoxes.filter((l) => l.input.checked).length;
      const ns = Math.max(1, parseInt(samples.value, 10) || 1);
      estimate.textContent = `${NF.format(np * nv * ns)} AI requests (${np} prompts × ${nv} providers × ${ns} samples). Hosted providers bill these to your own API key.`;
    }
    [...provBoxes.map((l) => l.input), ...promptBoxes.map((l) => l.firstChild), samples].forEach((x) => x.addEventListener('input', update));
    update();
    const start = btn('Start run', { kind: 'primary', iconName: 'play', onClick: async () => {
      const provider_ids = provBoxes.filter((l) => l.input.checked).map((l) => Number(l.input.value));
      const prompt_ids = promptBoxes.filter((l) => l.firstChild.checked).map((l) => Number(l.firstChild.value));
      if (!provider_ids.length || !prompt_ids.length) { toast('Pick at least one provider and one prompt', { type: 'error' }); return; }
      const run = await POST('/visibility/runs', { site_id: siteId, provider_ids, prompt_ids, samples: Math.max(1, parseInt(samples.value, 10) || 1) });
      toast(`Run #${run.id} started`, { type: 'success' });
      go(`#/visibility/${run.id}`);
    } });
    mount(runEl, h('div', { class: 'stack' },
      h('div', { class: 'field' }, h('span', { class: 'label' }, 'Providers'), h('div', { class: 'stack-sm' }, provBoxes)),
      h('div', { class: 'field' }, h('div', { class: 'row-between' }, h('span', { class: 'label' }, 'Prompts'), allToggle), h('div', { class: 'pick-list', role: 'group', 'aria-label': 'Prompts to run' }, promptBoxes)),
      field('Samples per prompt', samples, { hint: 'AI answers vary. More samples give steadier numbers.' }),
      estimate, h('div', { class: 'form-actions', style: { marginTop: 0 } }, start)));
  }

  const loadRuns = () => asyncSection(runsEl, () => GET(`/visibility/runs${qs({ site_id: siteId })}`), (runs) => runs.length ? visibilityRunsTable(runs)
    : empty({ iconName: 'visibility', title: 'No runs yet', text: 'Results from each run appear here.', compact: true }));

  loadPrompts();
  loadRuns();
  ctx.on('visibility_progress', (ev) => {
    const el = runsEl.querySelector(`[data-run-progress="${ev.run_id}"]`);
    if (el) el.textContent = `${NF.format(ev.done || 0)} / ${NF.format(ev.total || 0)}`;
    else if (runsEl.isConnected) loadRuns();
  });
  ctx.on('visibility_done', () => { if (runsEl.isConnected) loadRuns(); });
}

function addPromptsDialog(siteId, onSaved) {
  const ta = textarea({ rows: 6, placeholder: 'One prompt per line, for example:\nWhat is the best project management tool for small agencies?' });
  const cat = input({ list: 'promptCats', placeholder: 'e.g. best, comparison' });
  const dl = h('datalist', { id: 'promptCats' }, PROMPT_CATEGORIES.map((c) => h('option', { value: c })));
  const m = modal({ title: 'Add prompts', body: h('div', { class: 'stack' }, field('Prompts', ta, { hint: 'Write them the way a customer would ask an AI assistant.' }), field('Category', cat), dl), actions: [
    btn('Cancel', { onClick: () => m.close() }),
    btn('Save prompts', { kind: 'primary', onClick: async () => {
      const texts = ta.value.split('\n').map((x) => x.trim()).filter(Boolean);
      if (!texts.length) { toast('Write at least one prompt', { type: 'error' }); ta.focus(); return; }
      await POST('/prompts', { site_id: siteId, texts, ...(cat.value.trim() ? { category: cat.value.trim() } : {}) });
      m.close();
      toast(`Saved ${fmt.plural(texts.length, 'prompt')}`, { type: 'success' });
      onSaved();
    } })] });
}

function suggestPromptsDialog(siteId, onSaved) {
  const cat = select(PROMPT_CATEGORIES.map((c) => ({ value: c, label: c[0].toUpperCase() + c.slice(1) })), 'best');
  const topics = chipsInput([], { placeholder: 'Topic or product, then Enter', label: 'topic' });
  const loc = input({ placeholder: 'Optional, e.g. Berlin' });
  const out = h('div');
  let picks = [];
  const saveBtn = btn('Save selected', { kind: 'primary', disabled: true, onClick: async () => {
    const texts = picks.filter((p) => p.input.checked).map((p) => p.text);
    if (!texts.length) { toast('Select at least one suggestion', { type: 'error' }); return; }
    await POST('/prompts', { site_id: siteId, texts, category: cat.value });
    m.close();
    toast(`Saved ${fmt.plural(texts.length, 'prompt')}`, { type: 'success' });
    onSaved();
  } });
  const gen = btn('Generate suggestions', { iconName: 'sparkle', onClick: async () => {
    const body = { site_id: siteId, category: cat.value };
    const t = topics.getValues();
    if (t.length) body.topics = t;
    if (loc.value.trim()) body.location = loc.value.trim();
    mount(out, loading(4));
    const res = await POST('/prompts/generate', body);
    const sugg = res.suggestions || [];
    picks = sugg.map((text) => { const inp = h('input', { type: 'checkbox', checked: true }); return { text, input: inp, el: h('label', null, inp, h('span', null, text)) }; });
    saveBtn.disabled = !picks.length;
    const all = checkbox('Select all', true);
    all.input.addEventListener('change', () => picks.forEach((p) => { p.input.checked = all.input.checked; }));
    mount(out, picks.length ? h('div', { class: 'stack-sm' }, h('div', { class: 'row-between' }, h('span', { class: 'label small' }, `${sugg.length} suggestions`), all), h('div', { class: 'pick-list' }, picks.map((p) => p.el)))
      : empty({ title: 'No suggestions', text: 'Add a topic or set the site’s brand and competitors, then try again.', compact: true }));
  } });
  const m = modal({ title: 'Suggest prompts', wide: true, body: h('div', { class: 'stack' },
    h('p', { class: 'muted', style: { margin: 0 } }, 'HEO fills templates with your brand, competitors and topics. Nothing is saved until you pick.'),
    h('div', { class: 'grid g-3' }, field('Category', cat), field('Topics', topics), field('Location', loc)),
    h('div', null, gen), out),
  actions: [btn('Cancel', { onClick: () => m.close() }), saveBtn] });
}

/* Run detail */
async function pageVisibilityRun(ctx) {
  const id = Number(ctx.params.id);
  const root = ctx.root;
  ctx.crumbs([{ label: 'AI Visibility', href: '#/visibility' }, { label: `Run #${id}` }]);
  let bar = null;
  let progText = null;
  const load = async () => {
    mount(root, loading(5));
    let run;
    try { [run] = await Promise.all([GET(`/visibility/runs/${id}`), store.getSites()]); } catch (err) {
      mount(root, pageHead(`Run #${id}`), err.status === 404 ? card({ body: empty({ title: 'Run not found', action: btn('AI Visibility', { href: '#/visibility', kind: 'primary' }) }) }) : errorBox(err, load));
      return;
    }
    const site = store.siteById(run.site_id);
    const m = run.metrics || {};
    const responses = run.responses || [];
    const running = run.status === 'running' || run.status === 'queued';
    const brandNames = new Set([site && site.brand, ...(site ? site.aliases || [] : [])].filter(Boolean).map((x) => x.toLowerCase()));
    responses.forEach((r) => (r.mentions || []).forEach((mn) => { if (mn.is_brand) brandNames.add(String(mn.name).toLowerCase()); }));
    const siteHost = site ? (site.host || fmt.host(site.url)).replace(/^www\./, '') : '';
    bar = running ? progressBar(run.total ? run.done / run.total : null, { label: 'Run progress' }) : null;
    progText = running ? h('span', { class: 'small muted', 'aria-live': 'polite' }, `${NF.format(run.done || 0)} of ${NF.format(run.total || 0)} requests`) : null;
    ctx.crumbs([{ label: 'AI Visibility', href: `#/visibility?site=${run.site_id}` }, { label: `Run #${id}` }]);
    const sov = (m.share_of_voice || []).slice().sort((a, b) => (b.share || 0) - (a.share || 0)).slice(0, 12);
    const domains = (m.top_cited_domains || []).slice(0, 12);
    mount(root,
      pageHead(`Run #${id}`, h('span', null, site ? h('a', { href: `#/sites/${site.id}/visibility` }, site.name || site.host) : `Site #${run.site_id}`, ` · started ${fmt.date(run.created_at)}`), [
        statusBadge(run.status),
        btn('All runs', { href: `#/visibility?site=${run.site_id}` }),
      ]),
      running ? card({ body: h('div', { class: 'stack-sm' }, h('div', { class: 'row-between' }, h('strong', null, 'Asking AI assistants…'), progText), bar), cls: 'mb-16' }) : null,
      h('div', { class: 'grid g-4' },
        kpiCard({ label: 'Brand mention rate', value: fmt.pct(m.brand_mention_rate, 'Calculated when responses arrive'), iconName: 'aeo', foot: 'Answers that name your brand' }),
        kpiCard({ label: 'Brand citation rate', value: fmt.pct(m.brand_citation_rate, 'Calculated when responses arrive'), iconName: 'link', foot: 'Answers that link to your site' }),
        kpiCard({ label: 'Responses', value: fmt.num(m.responses != null ? m.responses : responses.length), iconName: 'list', foot: `${fmt.plural(run.total || 0, 'request')} planned` }),
        kpiCard({ label: 'Providers', value: fmt.num((m.by_provider || []).length), iconName: 'providers' })),
      h('div', { class: 'grid g-2 mt-16' },
        card({ title: 'Share of voice', sub: 'Share of all brand mentions across answers', body: sov.length ? barChart(sov.map((x) => ({ label: x.name, value: fmt.pctNum(x.share), display: `${fmt.pct(x.share)} · ${NF.format(x.mentions || 0)}`, highlight: brandNames.has(String(x.name).toLowerCase()) })), { max: 100 })
          : empty({ iconName: 'activity', title: running ? 'Waiting for answers' : 'No brands mentioned', compact: true }) }),
        card({ title: 'Top cited domains', sub: 'Sources the AI answers pointed to', body: domains.length ? barChart(domains.map((d) => ({ label: d.domain, value: d.count || 0, highlight: siteHost && String(d.domain).replace(/^www\./, '').endsWith(siteHost) })))
          : empty({ iconName: 'link', title: running ? 'Waiting for answers' : 'No citations', text: running ? null : 'Providers with web search return citations more often.', compact: true }) })),
      card({ title: 'By provider', flush: true, cls: 'mt-16', body: (m.by_provider || []).length ? dataTable([
        { key: 'provider', label: 'Provider', render: (p) => h('span', { class: 'cell-main' }, p.provider) },
        { key: 'responses', label: 'Responses', align: 'right' },
        { key: 'mention_rate', label: 'Mention rate', align: 'right', defaultDir: 'desc', render: (p) => fmt.pct(p.mention_rate) },
        { key: 'citation_rate', label: 'Citation rate', align: 'right', defaultDir: 'desc', render: (p) => fmt.pct(p.citation_rate) },
      ], m.by_provider, { filter: false, label: 'By provider' }) : empty({ title: 'No provider data yet', compact: true }) }),
      card({ title: 'Responses', sub: 'Every answer, with brand mentions highlighted and citations listed', cls: 'mt-16', body: responsesView(responses) }));
  };
  await load();
  ctx.on('visibility_progress', (ev) => {
    if (ev.run_id !== id || !bar) return;
    bar.set(ev.total ? ev.done / ev.total : null);
    if (progText) progText.textContent = `${NF.format(ev.done || 0)} of ${NF.format(ev.total || 0)} requests`;
  });
  ctx.on('visibility_done', (ev) => { if (ev.run_id === id && ctx.alive()) { toast(`Run #${id} finished`, { type: 'success' }); load(); } });
}

function escapeRe(x) { return x.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'); }

/** Wrap mention names in <mark>, built with DOM nodes (no HTML injection). */
function highlightMentions(text, mentions) {
  const names = new Map();
  for (const m of mentions || []) if (m && m.name && String(m.name).trim().length > 1) names.set(String(m.name).toLowerCase(), m.is_brand || names.get(String(m.name).toLowerCase()));
  if (!names.size) return [text];
  const re = new RegExp(`(${Array.from(names.keys()).sort((a, b) => b.length - a.length).map(escapeRe).join('|')})`, 'gi');
  const out = [];
  let last = 0;
  text.replace(re, (match, _g, offset) => {
    if (offset > last) out.push(text.slice(last, offset));
    out.push(h('mark', { class: names.get(match.toLowerCase()) ? 'brand' : null }, match));
    last = offset + match.length;
    return match;
  });
  if (last < text.length) out.push(text.slice(last));
  return out;
}

function responsesView(responses) {
  if (!responses.length) return empty({ iconName: 'aeo', title: 'No responses yet', text: 'Answers appear here as the run progresses.', compact: true });
  const providers = Array.from(new Set(responses.map((r) => r.provider))).sort();
  const q = input({ type: 'search', placeholder: 'Search prompts and answers…', 'aria-label': 'Search responses', 'data-search': '' });
  const prov = select([{ value: '', label: 'All providers' }, ...providers.map((p) => ({ value: p, label: p }))], '', { 'aria-label': 'Filter by provider', style: { width: 'auto' } });
  const show = select([{ value: '', label: 'All answers' }, { value: 'mentioned', label: 'Brand mentioned' }, { value: 'missing', label: 'Brand not mentioned' }, { value: 'cited', label: 'Brand cited' }, { value: 'error', label: 'Errors' }], '', { 'aria-label': 'Filter answers', style: { width: 'auto' } });
  const list = h('div');
  const count = h('span', { class: 'small muted', 'aria-live': 'polite' });
  function render() {
    const t = q.value.trim().toLowerCase();
    const f = responses.filter((r) => (!prov.value || r.provider === prov.value)
      && (!show.value || (show.value === 'mentioned' && r.brand_mentioned) || (show.value === 'missing' && !r.brand_mentioned && !r.error) || (show.value === 'cited' && r.brand_cited) || (show.value === 'error' && r.error))
      && (!t || `${r.prompt} ${r.text || ''}`.toLowerCase().includes(t)));
    count.textContent = `${NF.format(f.length)} of ${NF.format(responses.length)}`;
    clear(list);
    if (!f.length) { list.appendChild(empty({ iconName: 'search', title: 'No matches', compact: true })); return; }
    f.slice(0, 200).forEach((r) => list.appendChild(responseItem(r)));
    if (f.length > 200) list.appendChild(h('p', { class: 'small muted' }, `Showing the first 200 of ${f.length}. Narrow the filter to see more.`));
  }
  q.addEventListener('input', debounce(render, 150));
  prov.addEventListener('change', render);
  show.addEventListener('change', render);
  render();
  return h('div', null, h('div', { class: 'row', style: { marginBottom: '12px' } }, h('div', { class: 'grow', style: { maxWidth: '320px' } }, q), prov, show, h('span', { style: { marginLeft: 'auto' } }, count)), list);
}

function responseItem(r) {
  const sentimentCls = { positive: 'ok', negative: 'bad', neutral: '' };
  return h('details', { class: 'response' },
    h('summary', null,
      h('span', { class: 'chev' }, icon('chevron', 14)),
      h('div', { class: 'grow' },
        h('div', { class: 'ellipsis', style: { fontWeight: 560 } }, r.prompt),
        h('div', { class: 'small muted' }, `${r.provider} · ${r.model || ''}${r.sample != null ? ` · sample ${r.sample}` : ''}`)),
      r.error ? badge('Error', 'bad') : (r.brand_mentioned ? badge('Mentioned', 'ok') : badge('Not mentioned', 'warn')),
      r.brand_cited ? badge('Cited', 'accent') : null,
      h('span', { class: 'small faint nowrap' }, fmt.ms(r.latency_ms))),
    h('div', { class: 'r-body' },
      r.error ? alertBox('error', 'The provider returned an error', r.error) : null,
      r.text ? h('div', { class: 'r-text' }, highlightMentions(r.text, r.mentions)) : null,
      (r.mentions || []).length ? h('div', null, h('div', { class: 'f-sec' }, h('h4', null, 'Mentions')),
        h('div', { class: 'chip-list' }, r.mentions.map((mn) => h('span', { class: `badge ${mn.is_brand ? 'accent' : 'outline'}`, title: `Position ${mn.position ?? '?'} · ${mn.sentiment || 'neutral'}` },
          mn.position != null ? `#${mn.position} ` : '', mn.name, mn.sentiment && mn.sentiment !== 'neutral' ? h('span', { class: `badge ${sentimentCls[mn.sentiment] || ''}`, style: { height: '16px', marginLeft: '4px' } }, mn.sentiment) : null)))) : null,
      (r.citations || []).length ? h('div', null, h('div', { class: 'f-sec' }, h('h4', null, 'Citations')),
        h('ul', { class: 'list', style: { border: '1px solid var(--border)', borderRadius: '8px' } }, r.citations.map((c) => h('li', null,
          badge(c.source === 'native' ? 'Native citation' : 'Found in text', c.source === 'native' ? 'accent' : 'outline', c.source === 'native' ? 'Returned by the provider as a source' : 'A link HEO found in the answer text'),
          h('div', { class: 'grow ellipsis' }, h('a', { href: c.url, target: '_blank', rel: 'noopener noreferrer nofollow', title: c.url }, c.url)),
          h('span', { class: 'small muted nowrap' }, c.domain))))) : h('div', { class: 'small muted' }, 'No citations in this answer.')));
}

/* -------------------------------------------------------------------------
 * 7.8 AI Crawlers & llms.txt
 * ------------------------------------------------------------------------- */

function pageLlms(ctx) {
  const tab = ['access', 'generate', 'validate'].includes(ctx.query.tab) ? ctx.query.tab : 'access';
  append(ctx.root,
    pageHead('AI Crawlers & llms.txt', 'See which AI bots may read your site, then generate and validate an llms.txt that points them to your best content.'),
    tabs([
      { id: 'access', label: 'AI access audit', render: (el) => el.appendChild(urlTool({ query: tab === 'access' ? ctx.query : {} }, {
        route: '#/llms?tab=access', button: 'Audit access', placeholder: 'https://example.com', busyText: 'Reading robots.txt and llms.txt…',
        run: (url) => POST('/ai-access', { url }),
        render: (a) => card({ title: 'AI access matrix', sub: a.robots_url, flush: true, body: aiAccessView(a) }),
        intro: introCard('shield', 'Who may crawl you?', 'HEO reads robots.txt and checks GPTBot, ClaudeBot, PerplexityBot, Google-Extended and other AI crawlers.'),
      })) },
      { id: 'generate', label: 'Generate llms.txt', render: (el) => el.appendChild(llmsGenerator({ site: ctx.query.site })) },
      { id: 'validate', label: 'Validate', render: (el) => el.appendChild(llmsValidator()) },
    ], tab, (t) => replaceHash(`#/llms?tab=${t}`), { label: 'llms.txt tools' }));
}

/** llms.txt generator. With siteId the site is fixed (site workspace). */
function llmsGenerator({ siteId, site } = {}) {
  const wrap = h('div', { class: 'stack' });
  const out = h('div');
  (async () => {
    let sites;
    try { sites = await store.getSites(); } catch (err) { mount(wrap, errorBox(err)); return; }
    let mode = sites.length ? 'site' : 'url';
    const seg = h('div', { class: 'seg', role: 'group', 'aria-label': 'Source' });
    const modes = [['site', 'Site (latest crawl)'], ['crawl', 'A specific crawl'], ...(siteId ? [] : [['url', 'Any URL (quick crawl)']])];
    const want = Number(site) || store.lastSite();
    const siteSel = sites.length ? siteSelect(sites, siteId || (sites.find((x) => x.id === want) ? want : sites[0].id), { 'aria-label': 'Site' }) : null;
    const crawlSel = select([], '', { 'aria-label': 'Crawl' });
    const urlInp = input({ type: 'url', placeholder: 'https://example.com', 'aria-label': 'Site URL' });
    const full = switchEl('Also build llms-full.txt (full page text)', false);
    const fields = h('div', { class: 'grid g-2' });
    async function loadCrawls() {
      if (!siteSel) return;
      mount(crawlSel, h('option', { value: '' }, 'Loading…'));
      try {
        const cs = (await GET(`/crawls${qs({ site_id: siteSel.value })}`)).filter((c) => c.status === 'done');
        mount(crawlSel, cs.length ? cs.map((c) => h('option', { value: c.id }, `#${c.id} · ${NF.format(c.pages_done || 0)} pages · ${fmt.date(c.started_at)}`)) : h('option', { value: '' }, 'No finished crawls'));
      } catch { mount(crawlSel, h('option', { value: '' }, 'Could not load crawls')); }
    }
    function renderFields() {
      clear(fields);
      $$('button', seg).forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.mode === mode)));
      if (mode === 'url') fields.appendChild(field('Site URL', urlInp, { hint: 'HEO crawls up to 50 pages to build the file.' }));
      else if (siteSel) {
        if (!siteId) fields.appendChild(field('Site', siteSel));
        if (mode === 'crawl') { fields.appendChild(field('Crawl', crawlSel)); loadCrawls(); }
      }
    }
    modes.forEach(([m, label]) => seg.appendChild(h('button', { type: 'button', 'data-mode': m, 'aria-pressed': 'false', disabled: m !== 'url' && !sites.length, onclick: () => { mode = m; renderFields(); } }, label)));
    if (siteSel) siteSel.addEventListener('change', () => { if (mode === 'crawl') loadCrawls(); });
    renderFields();
    const genBtn = btn('Generate', { kind: 'primary', iconName: 'sparkle', onClick: async () => {
      const body = { full: full.input.checked };
      if (mode === 'url') {
        const u = normalizeUrl(urlInp.value);
        if (!validUrl(u)) { toast('Enter a full web address', { type: 'error' }); urlInp.focus(); return; }
        body.url = u;
      } else if (mode === 'crawl') {
        if (!crawlSel.value) { toast('Pick a finished crawl, or run one first', { type: 'error' }); return; }
        body.crawl_id = Number(crawlSel.value);
      } else body.site_id = Number(siteSel.value);
      mount(out, card({ body: h('div', { class: 'row', style: { padding: '16px', justifyContent: 'center' } }, h('span', { class: 'spinner' }), h('span', { class: 'muted' }, mode === 'url' ? 'Crawling up to 50 pages and writing llms.txt…' : 'Writing llms.txt…')) }));
      try {
        const res = await POST('/llms/generate', body);
        mount(out, llmsResult(res));
      } catch (err) { mount(out, errorBox(err)); }
    } });
    mount(wrap, card({ title: 'Generate llms.txt', sub: 'A Markdown map of your most useful pages for AI assistants. Upload it to the root of your site.', body: h('div', { class: 'stack' },
      h('div', { class: 'field' }, h('span', { class: 'label' }, 'Build from'), seg), fields, full, h('div', null, genBtn)) }), out);
  })();
  mount(wrap, loading(3));
  return wrap;
}

function llmsResult(res) {
  const validateOut = h('div');
  return h('div', { class: 'stack' },
    card({ title: 'llms.txt', sub: `Built from ${fmt.plural(res.pages_used || 0, 'page')}`, actions: btn('Validate', { size: 'sm', iconName: 'checkCircle', onClick: async () => {
      mount(validateOut, loading(2));
      try { mount(validateOut, validationView(await POST('/llms/validate', { text: res.llms_txt }))); } catch (err) { mount(validateOut, errorBox(err)); }
    } }), body: h('div', { class: 'stack' }, codeBlock(res.llms_txt || '', { label: 'llms.txt', filename: 'llms.txt', wrap: true }), validateOut) }),
    res.llms_full_txt ? card({ title: 'llms-full.txt', sub: 'The full text of each page, for assistants that want everything in one file', body: codeBlock(res.llms_full_txt, { label: 'llms-full.txt', filename: 'llms-full.txt', wrap: true, maxHeight: '360px' }) }) : null);
}

function llmsValidator() {
  let mode = 'url';
  const seg = h('div', { class: 'seg', role: 'group', 'aria-label': 'Input type' });
  const urlInp = input({ type: 'url', placeholder: 'https://example.com/llms.txt', 'aria-label': 'llms.txt URL' });
  const ta = textarea({ rows: 10, class: 'input code', placeholder: '# Example\n\n> One-line summary\n\n## Docs\n\n- [Guide](https://example.com/guide): What it covers', 'aria-label': 'llms.txt content' });
  const fieldWrap = h('div');
  const out = h('div');
  function renderMode() {
    $$('button', seg).forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.mode === mode)));
    mount(fieldWrap, mode === 'url' ? field('URL of the llms.txt file', urlInp, { hint: 'Or the site root; HEO looks for /llms.txt.' }) : field('llms.txt content', ta));
  }
  [['url', 'From a URL'], ['text', 'Paste text']].forEach(([m, l]) => seg.appendChild(h('button', { type: 'button', 'data-mode': m, onclick: () => { mode = m; renderMode(); } }, l)));
  renderMode();
  const run = btn('Validate', { kind: 'primary', iconName: 'checkCircle', onClick: async () => {
    let body;
    if (mode === 'url') {
      const u = normalizeUrl(urlInp.value);
      if (!validUrl(u)) { toast('Enter a full web address', { type: 'error' }); urlInp.focus(); return; }
      body = { url: u };
    } else {
      if (!ta.value.trim()) { toast('Paste the llms.txt content first', { type: 'error' }); ta.focus(); return; }
      body = { text: ta.value };
    }
    mount(out, loading(3));
    try { mount(out, validationView(await POST('/llms/validate', body))); } catch (err) { mount(out, errorBox(err)); }
  } });
  return h('div', { class: 'stack' }, card({ title: 'Validate llms.txt', sub: 'Checks the structure against the llms.txt proposal: title, summary, sections and links.', body: h('div', { class: 'stack' }, seg, fieldWrap, h('div', null, run)) }), out);
}

function validationView(v) {
  const sections = v.sections || [];
  return card({ title: v.valid ? 'Valid llms.txt' : 'Problems found', actions: v.valid ? badge('Valid', 'ok') : badge('Invalid', 'bad'), body: h('div', { class: 'stack' },
    (v.errors || []).length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, `Errors (${v.errors.length})`), h('ul', { class: 'check-list' }, v.errors.map((e) => h('li', null, h('span', { class: 'ci no' }, icon('x', 13)), h('span', null, e))))) : null,
    (v.warnings || []).length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, `Warnings (${v.warnings.length})`), h('ul', { class: 'check-list' }, v.warnings.map((e) => h('li', null, h('span', { class: 'ci', style: { background: 'rgba(217,119,6,.14)', color: 'var(--warn)' } }, icon('alert', 13)), h('span', null, e))))) : null,
    !(v.errors || []).length && !(v.warnings || []).length ? h('p', { class: 'muted', style: { margin: 0 } }, 'No errors or warnings.') : null,
    sections.length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, 'Sections'), dataTable([
      { key: 'name', label: 'Section', render: (x) => h('span', { class: 'cell-main' }, x.name) },
      { key: 'links', label: 'Links', align: 'right', value: (x) => (Array.isArray(x.links) ? x.links.length : x.links), render: (x) => NF.format(Array.isArray(x.links) ? x.links.length : (x.links || 0)) },
    ], sections, { filter: false, label: 'Sections' })) : null) });
}

/* -------------------------------------------------------------------------
 * 7.9 Schema (structured data)
 * ------------------------------------------------------------------------- */

function pageSchema(ctx) {
  const tab = ctx.query.tab === 'validate' ? 'validate' : 'generate';
  append(ctx.root,
    pageHead('Schema', 'Generate Schema.org JSON-LD from a form, or validate the structured data already on a page.'),
    tabs([
      { id: 'generate', label: 'Generate', render: (el) => schemaGenerator(el, ctx.query.type) },
      { id: 'validate', label: 'Validate', render: (el) => el.appendChild(schemaValidator(ctx.query.url)) },
    ], tab, (t) => replaceHash(`#/schema${t === 'validate' ? '?tab=validate' : ''}`), { label: 'Schema tools' }));
}

function parseFieldValue(v) {
  const t = v.trim();
  if ((t.startsWith('{') && t.endsWith('}')) || (t.startsWith('[') && t.endsWith(']'))) {
    try { return JSON.parse(t); } catch { /* keep as text */ }
  }
  return t;
}

function schemaGenerator(el, initialType) {
  const body = h('div');
  el.appendChild(body);
  asyncSection(body, () => GET('/schema/types'), (types) => {
    if (!types.length) return card({ body: empty({ title: 'No schema types available', compact: true }) });
    let current = types.find((t) => t.type === initialType) || types[0];
    const search = input({ type: 'search', placeholder: 'Find a type…', 'aria-label': 'Find a schema type', 'data-search': '' });
    const list = h('div', { class: 'pick-list', role: 'listbox', 'aria-label': 'Schema types', style: { maxHeight: '520px' } });
    const formEl = h('div');
    const out = h('div', { class: 'mt-16' });
    function renderList() {
      const q = search.value.trim().toLowerCase();
      clear(list);
      types.filter((t) => !q || t.type.toLowerCase().includes(q)).forEach((t) => {
        const b = h('button', { type: 'button', role: 'option', 'aria-selected': String(t === current), class: 'btn ghost', style: { justifyContent: 'flex-start', width: '100%', fontWeight: t === current ? 650 : 500, background: t === current ? 'var(--accent-soft)' : '', color: t === current ? 'var(--accent-text)' : '' },
          onclick: () => { current = t; renderList(); renderForm(); replaceHash(`#/schema?type=${encodeURIComponent(t.type)}`); } }, icon('schema', 14), t.type);
        list.appendChild(b);
      });
      if (!list.children.length) list.appendChild(h('div', { class: 'small muted', style: { padding: '8px' } }, 'No type matches'));
    }
    function renderForm() {
      clear(out);
      const inputs = new Map();
      const mk = (name, required) => {
        const inp = input({ placeholder: required ? 'Required' : 'Recommended' });
        inputs.set(name, inp);
        return field(name, inp, { required });
      };
      const custom = h('div', { class: 'stack-sm' });
      const addCustom = () => {
        const k = input({ placeholder: 'property', 'aria-label': 'Property name', style: { maxWidth: '200px' } });
        const v = input({ placeholder: 'value or JSON', 'aria-label': 'Property value' });
        const rowEl = h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, k, v, btn('', { size: 'sm', kind: 'ghost', iconName: 'x', title: 'Remove property', onClick: () => rowEl.remove() }));
        rowEl._kv = [k, v];
        custom.appendChild(rowEl);
        k.focus();
      };
      const gen = btn('Generate JSON-LD', { kind: 'primary', iconName: 'sparkle', onClick: async () => {
        const fields = {};
        inputs.forEach((inp, name) => { if (inp.value.trim()) fields[name] = parseFieldValue(inp.value); });
        $$('.row', custom).forEach((r) => { const [k, v] = r._kv || []; if (k && k.value.trim() && v.value.trim()) fields[k.value.trim()] = parseFieldValue(v.value); });
        const missing = (current.required || []).filter((n) => !fields[n]);
        if (missing.length) toast(`Missing required: ${missing.join(', ')}. Generating anyway so you can see the warnings.`, { type: 'info' });
        mount(out, loading(4));
        try {
          const res = await POST('/schema/generate', { type: current.type, fields });
          const json = pretty(res.jsonld);
          mount(out, card({ title: `${current.type} JSON-LD`, body: h('div', { class: 'stack' },
            (res.warnings || []).length ? alertBox('warn', 'Warnings', null, h('ul', { style: { margin: '4px 0 0', paddingLeft: '18px' } }, res.warnings.map((w) => h('li', null, w)))) : alertBox('info', null, 'No warnings. Test it with the validator after you publish.'),
            codeBlock(json, { label: 'JSON-LD', filename: `${current.type.toLowerCase()}.jsonld` }),
            codeBlock(res.script_tag || `<script type="application/ld+json">\n${json}\n</script>`, { label: 'HTML script tag' })) }));
        } catch (err) { mount(out, errorBox(err)); }
      } });
      mount(formEl, card({ title: current.type, sub: 'Text values, or JSON for nested objects such as {"@type":"Person","name":"Ada"}', body: h('form', { class: 'stack', onsubmit: (e) => { e.preventDefault(); gen.click(); } },
        (current.required || []).length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, 'Required'), h('div', { class: 'form-grid' }, current.required.map((n) => mk(n, true)))) : null,
        (current.recommended || []).length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, 'Recommended'), h('div', { class: 'form-grid' }, current.recommended.map((n) => mk(n, false)))) : null,
        h('div', null, h('h3', { style: { marginBottom: '8px' } }, 'Other properties'), custom, h('div', { class: 'mt-8' }, btn('Add property', { size: 'sm', iconName: 'plus', onClick: addCustom }))),
        h('div', { class: 'form-actions', style: { marginTop: 0 } }, gen), h('button', { type: 'submit', hidden: true })) }));
    }
    search.addEventListener('input', renderList);
    renderList();
    renderForm();
    return h('div', null, h('div', { class: 'grid', style: { gridTemplateColumns: 'minmax(200px, 260px) minmax(0, 1fr)', alignItems: 'start' } },
      card({ title: 'Type', body: h('div', { class: 'stack-sm' }, search, list) }), formEl), out);
  });
}

function schemaValidator(initialUrl) {
  let mode = 'url';
  const seg = h('div', { class: 'seg', role: 'group', 'aria-label': 'Input type' });
  const urlInp = input({ type: 'url', placeholder: 'https://example.com/page', 'aria-label': 'Page URL', value: initialUrl || '' });
  const ta = textarea({ rows: 10, class: 'input code', placeholder: '{\n  "@context": "https://schema.org",\n  "@type": "Organization",\n  "name": "…"\n}', 'aria-label': 'JSON-LD' });
  const fieldWrap = h('div');
  const out = h('div');
  function renderMode() {
    $$('button', seg).forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.mode === mode)));
    mount(fieldWrap, mode === 'url' ? field('Page URL', urlInp) : field('JSON-LD', ta, { hint: 'Paste the JSON only, without the <script> tag.' }));
  }
  [['url', 'From a URL'], ['jsonld', 'Paste JSON-LD']].forEach(([m, l]) => seg.appendChild(h('button', { type: 'button', 'data-mode': m, onclick: () => { mode = m; renderMode(); } }, l)));
  renderMode();
  const run = btn('Validate', { kind: 'primary', iconName: 'checkCircle', onClick: async () => {
    let body;
    if (mode === 'url') {
      const u = normalizeUrl(urlInp.value);
      if (!validUrl(u)) { toast('Enter a full web address', { type: 'error' }); urlInp.focus(); return; }
      body = { url: u };
    } else {
      const raw = ta.value.trim().replace(/^<script[^>]*>/i, '').replace(/<\/script>$/i, '').trim();
      try { body = { jsonld: JSON.parse(raw) }; } catch (err) { toast(`That is not valid JSON: ${err.message}`, { type: 'error' }); ta.focus(); return; }
    }
    mount(out, loading(3));
    try {
      const res = await POST('/schema/validate', body);
      const items = res.items || [];
      mount(out, items.length ? h('div', { class: 'stack' }, items.map((it) => card({ title: it.type || 'Unknown type',
        actions: (it.errors || []).length ? badge(`${it.errors.length} errors`, 'bad') : (it.warnings || []).length ? badge(`${it.warnings.length} warnings`, 'warn') : badge('Valid', 'ok'),
        body: h('div', { class: 'stack-sm' },
          (it.errors || []).map((e) => h('div', { class: 'row', style: { flexWrap: 'nowrap', alignItems: 'flex-start' } }, h('span', { style: { color: 'var(--bad)' } }, icon('xCircle', 16)), h('span', null, e))),
          (it.warnings || []).map((w) => h('div', { class: 'row', style: { flexWrap: 'nowrap', alignItems: 'flex-start' } }, h('span', { style: { color: 'var(--warn)' } }, icon('alert', 16)), h('span', null, w))),
          h('details', null, h('summary', { class: 'small muted', style: { cursor: 'pointer' } }, 'Show raw JSON-LD'), h('div', { class: 'mt-8' }, codeBlock(pretty(it.raw), { label: 'JSON-LD' })))) })))
        : card({ body: empty({ iconName: 'schema', title: 'No structured data found', text: 'Generate JSON-LD in the Generate tab and add it to the page.', compact: true }) }));
    } catch (err) { mount(out, errorBox(err)); }
  } });
  if (initialUrl) setTimeout(() => run.click(), 0);
  return h('div', { class: 'stack' }, card({ title: 'Validate structured data', body: h('div', { class: 'stack' }, seg, fieldWrap, h('div', null, run)) }), out);
}

/* -------------------------------------------------------------------------
 * 7.10 Keywords
 * ------------------------------------------------------------------------- */

async function pageKeywords(ctx) {
  append(ctx.root, pageHead('Keywords', 'Track the searches that matter per site. HEO classifies intent and questions locally; volume and difficulty appear only when a data provider supplies them.'));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); keywordsPanel(siteId, body); });
}

const INTENT_CLS = { informational: 'accent', commercial: 'warn', transactional: 'ok', navigational: 'outline', local: '' };

function keywordsPanel(siteId, el) {
  const tableEl = h('div');
  let keywords = [];
  const NO_DATA = 'Connect a data provider to see this. HEO never shows made-up numbers.';

  // Add / import
  const ta = textarea({ rows: 4, placeholder: 'One keyword per line' });
  const group = input({ placeholder: 'Optional group' });
  const addBtn = btn('Add keywords', { kind: 'primary', iconName: 'plus', onClick: async () => {
    const list = ta.value.split('\n').map((x) => x.trim()).filter(Boolean);
    if (!list.length) { toast('Type at least one keyword', { type: 'error' }); ta.focus(); return; }
    await POST('/keywords', { site_id: siteId, keywords: list, ...(group.value.trim() ? { group: group.value.trim() } : {}) });
    ta.value = '';
    toast(`Added ${fmt.plural(list.length, 'keyword')}`, { type: 'success' });
    load();
  } });
  const file = h('input', { type: 'file', accept: '.csv,text/csv,text/plain', class: 'visually-hidden', 'aria-label': 'CSV file' });
  const importCsv = async (csv) => {
    if (!csv.trim()) { toast('The CSV is empty', { type: 'error' }); return; }
    const res = await POST('/keywords/import', { site_id: siteId, csv });
    toast(`Imported ${fmt.plural(res.imported || 0, 'keyword')}`, { type: 'success' });
    load();
  };
  file.addEventListener('change', async () => {
    const f = file.files && file.files[0];
    if (!f) return;
    try { await importCsv(await f.text()); } catch (err) { toastError(err, 'Import failed'); }
    file.value = '';
  });
  const importBtn = btn('Import CSV', { iconName: 'upload', onClick: () => file.click() });
  const pasteBtn = btn('Paste CSV', { kind: 'ghost', onClick: () => {
    const t = textarea({ rows: 8, class: 'input code', placeholder: 'keyword,group\nbest crm for agencies,crm\ncrm pricing,crm' });
    const m = modal({ title: 'Paste CSV', body: field('CSV', t, { hint: 'First column is the keyword. An optional column named "group" sets the group.' }), actions: [
      btn('Cancel', { onClick: () => m.close() }), btn('Import', { kind: 'primary', onClick: async () => { await importCsv(t.value); m.close(); } })] });
  } });

  // Filters for the table
  const intentSel = select([{ value: '', label: 'All intents' }, ...Object.keys(INTENT_CLS).map((x) => ({ value: x, label: x[0].toUpperCase() + x.slice(1) }))], '', { 'aria-label': 'Filter by intent', style: { width: 'auto' } });
  const qOnly = checkbox('Questions only', false);
  let table = null;
  intentSel.addEventListener('change', () => table && table.refresh());
  qOnly.input.addEventListener('change', () => table && table.refresh());

  async function load() {
    mount(tableEl, loading(5));
    try { keywords = await GET(`/keywords${qs({ site_id: siteId })}`); } catch (err) { mount(tableEl, errorBox(err, load)); return; }
    if (!keywords.length) { mount(tableEl, empty({ iconName: 'keywords', title: 'No keywords yet', text: 'Add keywords above or import a CSV. HEO tags each with search intent and whether it is a question.', compact: true })); return; }
    table = dataTable([
      { key: 'keyword', label: 'Keyword', render: (k) => h('span', { class: 'cell-main' }, k.keyword) },
      { key: 'intent', label: 'Intent', render: (k) => (k.intent ? badge(k.intent, INTENT_CLS[k.intent] || '') : '') },
      { key: 'is_question', label: 'Question', render: (k) => (k.is_question ? badge('Question', 'accent') : '') },
      { key: 'group', label: 'Group', render: (k) => k.group || h('span', { class: 'faint' }, '—') },
      { key: 'volume', label: 'Volume', align: 'right', defaultDir: 'desc', render: (k) => fmt.num(k.volume, NO_DATA) },
      { key: 'difficulty', label: 'Difficulty', align: 'right', defaultDir: 'desc', render: (k) => fmt.num(k.difficulty == null ? null : Math.round(k.difficulty), NO_DATA) },
      { key: 'cpc', label: 'CPC', align: 'right', defaultDir: 'desc', render: (k) => (k.cpc == null ? na(NO_DATA) : `$${Number(k.cpc).toFixed(2)}`) },
      { key: 'source', label: 'Source', render: (k) => h('span', { class: 'small muted' }, k.source) },
      { key: 'del', label: '', sortable: false, filter: false, render: (k) => btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', title: `Delete ${k.keyword}`, onClick: async () => { await DEL(`/keywords/${k.id}`); keywords = keywords.filter((x) => x.id !== k.id); table.setRows(keywords); toast('Keyword deleted', { type: 'success' }); } }) },
    ], keywords, { filterPlaceholder: 'Filter keywords…', tools: [intentSel, qOnly], extraFilter: (k) => (!intentSel.value || k.intent === intentSel.value) && (!qOnly.input.checked || k.is_question), label: 'Keywords' });
    mount(tableEl, table);
  }

  const clustersEl = h('div');
  const cannEl = h('div');
  el.appendChild(h('div', { class: 'stack' },
    card({ title: 'Add keywords', actions: (() => { const b = btn('Get volume & CPC', { size: 'sm', iconName: 'download', title: 'Fill search volume, CPC and difficulty from DataForSEO (uses your DataForSEO credit)' }); b.addEventListener('click', () => runBusy(b, async () => { const r = await POST('/keywords/data', { site_id: siteId }); toast(`Updated ${r.updated} keywords from DataForSEO`, { type: 'success' }); load(); })); return b; })(), body: h('div', { class: 'grid', style: { gridTemplateColumns: 'minmax(0, 2fr) minmax(200px, 1fr)', alignItems: 'end' } },
      field('Keywords', ta), h('div', { class: 'stack-sm' }, field('Group', group), h('div', { class: 'row' }, addBtn, importBtn, pasteBtn, file))) }),
    tabs([
      { id: 'list', label: 'Keywords', render: (p) => { p.appendChild(card({ flush: true, body: tableEl })); } },
      { id: 'clusters', label: 'Clusters', render: (p) => {
        p.appendChild(card({ title: 'Clusters', sub: 'Keywords grouped by shared meaning, so one page can target each cluster.', actions: btn('Build clusters', { kind: 'primary', size: 'sm', iconName: 'layers', onClick: async () => {
          mount(clustersEl, loading(4));
          try {
            const res = await POST('/keywords/cluster', { site_id: siteId });
            const cl = res.clusters || [];
            mount(clustersEl, cl.length ? h('div', { class: 'grid g-auto' }, cl.map((c) => h('div', { class: 'card', style: { padding: '16px', boxShadow: 'none', background: 'var(--surface-2)' } },
              h('div', { class: 'row-between' }, h('h3', null, c.label), badge(String((c.keywords || []).length))), h('div', { class: 'mt-8' }, chipList(c.keywords || [], 'neutral')))))
              : empty({ title: 'No clusters', text: 'Add more keywords, then build clusters again.', compact: true }));
          } catch (err) { mount(clustersEl, errorBox(err)); }
        } }), body: clustersEl }));
        if (!clustersEl.firstChild) mount(clustersEl, empty({ iconName: 'layers', title: 'Group your keywords', text: 'Press Build clusters to group this site’s keywords.', compact: true }));
      } },
      { id: 'cannibalization', label: 'Cannibalization', render: (p) => {
        p.appendChild(card({ title: 'Cannibalization', sub: 'Keywords that several pages compete for, from the site’s latest crawl', actions: btn('', { size: 'sm', kind: 'ghost', iconName: 'refresh', title: 'Check again', onClick: () => loadCann() }), body: cannEl }));
        loadCann();
      } },
    ], 'list', null, { label: 'Keyword views' })));

  function loadCann() {
    return asyncSection(cannEl, () => GET(`/keywords/cannibalization${qs({ site_id: siteId })}`), (rows) => rows.length ? dataTable([
      { key: 'keyword', label: 'Keyword', render: (r) => h('span', { class: 'cell-main' }, r.keyword) },
      { key: 'pages', label: 'Competing pages', value: (r) => (r.pages || []).join(' '), render: (r) => h('div', { class: 'stack-sm', style: { gap: '2px' } }, (r.pages || []).map((u) => h('a', { href: `#/analyze?url=${encodeURIComponent(u)}`, class: 'small break', title: 'Analyze this page' }, u))) },
      { key: 'count', label: 'Pages', align: 'right', defaultDir: 'desc', value: (r) => (r.pages || []).length },
    ], rows, { filterPlaceholder: 'Filter…', initialSort: { key: 'count', dir: 'desc' }, label: 'Cannibalization' })
      : empty({ iconName: 'checkCircle', title: 'No cannibalization found', text: 'Each keyword maps to at most one page in the latest crawl. If you have not crawled this site yet, run a crawl first.', compact: true }));
  }
  load();
}

/* -------------------------------------------------------------------------
 * 7.11 AI Providers
 * ------------------------------------------------------------------------- */

const PROVIDER_KINDS = [
  { value: 'openai', label: 'OpenAI' },
  { value: 'anthropic', label: 'Anthropic' },
  { value: 'gemini', label: 'Google Gemini' },
  { value: 'perplexity', label: 'Perplexity' },
  { value: 'openrouter', label: 'OpenRouter' },
  { value: 'ollama', label: 'Ollama (local)' },
  { value: 'openai_compatible', label: 'OpenAI-compatible' },
];
const kindLabel = (k) => (PROVIDER_KINDS.find((x) => x.value === k) || { label: k }).label;

/** Pick a provider's model from its live list (fetched on open, refreshable). */
function modelPicker(p, done) {
  const search = input({ placeholder: 'Search models…', 'aria-label': 'Search models' });
  const listEl = h('div', { class: 'model-list' });
  const info = h('div', { class: 'small muted' });
  let models = [];
  const render = () => {
    const q = search.value.trim().toLowerCase();
    const shown = models.filter((m) => !q || m.id.toLowerCase().includes(q) || String(m.name || '').toLowerCase().includes(q)).slice(0, 300);
    mount(listEl, shown.length ? shown.map((m) => h('button', { type: 'button', class: `model-row${m.id === p.model ? ' current' : ''}`, onclick: async () => { await PUT(`/providers/${p.id}`, { model: m.id }); toast(`${p.name} now uses ${m.id}`, { type: 'success' }); dlg.close(); store.getProviders(true); if (done) done(); } },
      h('span', { class: 'cell-main' }, m.id), h('span', { class: 'small muted' }, [m.name !== m.id ? m.name : null, m.context_length ? `${NF.format(m.context_length)} tokens` : null, m.prompt_price_per_mtok != null ? `$${m.prompt_price_per_mtok}/M in · $${m.completion_price_per_mtok}/M out` : null].filter(Boolean).join(' · ')))) : empty({ title: 'No models match', compact: true }));
  };
  const load = async () => { mount(listEl, loading(3)); try { const r = await POST('/providers/models', { provider_id: p.id }); models = r.models; info.textContent = `${r.count} models from ${p.name}, fetched at ${new Date(r.fetched_at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`; render(); } catch (err) { mount(listEl, errorBox(err, load)); } };
  search.addEventListener('input', render);
  const dlg = modal({ title: `Choose a model for ${p.name}`, wide: true, body: h('div', { class: 'stack-sm' }, h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, search, btn('Refresh', { size: 'sm', iconName: 'refresh', onClick: load })), info, listEl) });
  load();
}

async function pageProviders(ctx) {
  const root = ctx.root;
  append(root, pageHead('AI Providers', 'Connect the AI assistants HEO asks during visibility runs. Keys stay on this computer and are never shown again after you save them.'));
  const presetsEl = h('div');
  const listEl = h('div');

  // Add form
  const name = input({ placeholder: 'e.g. GPT with web search' });
  const kind = select(PROVIDER_KINDS, 'openai');
  const baseUrl = input({ type: 'url', placeholder: 'Default for this provider' });
  const model = input({ placeholder: 'e.g. gpt-4o-mini', list: 'heoModelList' });
  const modelList = h('datalist', { id: 'heoModelList' });
  const modelInfo = h('span', { class: 'small muted' });
  const refreshModels = btn('Refresh models', { size: 'sm', iconName: 'refresh', title: 'Fetch the provider’s current model list' });
  const key = input({ type: 'password', autocomplete: 'new-password', placeholder: 'Paste your API key' });
  refreshModels.addEventListener('click', () => runBusy(refreshModels, async () => {
    const r = await POST('/providers/models', { kind: kind.value, base_url: baseUrl.value.trim() || undefined, api_key: key.value || undefined });
    mount(modelList, r.models.map((m) => h('option', { value: m.id }, [m.name !== m.id ? m.name : null, m.context_length ? `${NF.format(m.context_length)} tokens` : null, m.prompt_price_per_mtok != null ? `$${m.prompt_price_per_mtok}/M in` : null].filter(Boolean).join(' · '))));
    modelInfo.textContent = `${r.count} models available — start typing in Model to pick one.`;
    model.focus();
  }));
  const web = switchEl('Use web search when the provider supports it', false);
  const keyHint = h('span', null, 'Stored locally. HEO never displays it again.');
  const formCard = card({ title: 'Add a provider', id: 'providerForm', body: h('form', { class: 'stack', autocomplete: 'off', onsubmit: (e) => { e.preventDefault(); runBusy(saveBtn, save); } },
    h('div', { class: 'grid g-2' }, field('Name', name, { required: true }), field('Kind', kind)),
    field('Model', h('div', { class: 'stack-sm' }, h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, model, refreshModels), modelInfo, modelList), { required: true }),
    field('Base URL', baseUrl, { hint: 'Only needed for OpenAI-compatible servers, proxies or a remote Ollama.' }),
    field('API key', key, { hint: keyHint }),
    web,
    h('div', { class: 'form-actions', style: { marginTop: 0 } }, h('button', { class: 'btn', type: 'reset', onclick: () => setTimeout(() => { kind.value = 'openai'; }, 0) }, 'Clear'))) });
  const saveBtn = h('button', { class: 'btn primary', type: 'submit' }, icon('plus', 15), 'Save provider');
  $('.form-actions', formCard).appendChild(saveBtn);

  async function save() {
    if (!name.value.trim() || !model.value.trim()) { toast('Name and model are required', { type: 'error' }); (name.value.trim() ? model : name).focus(); return; }
    const body = { name: name.value.trim(), kind: kind.value, model: model.value.trim(), web_search: web.input.checked };
    if (baseUrl.value.trim()) body.base_url = baseUrl.value.trim();
    if (key.value) body.api_key = key.value;
    await POST('/providers', body);
    key.value = '';
    name.value = '';
    model.value = '';
    baseUrl.value = '';
    toast(`Added ${body.name}`, { type: 'success' });
    loadList();
  }

  function usePreset(p) {
    kind.value = p.kind;
    name.value = p.name;
    model.value = p.default_model || '';
    baseUrl.value = p.base_url || '';
    key.placeholder = p.needs_key ? 'Paste your API key (required)' : 'Not needed for this provider';
    web.input.checked = !!p.supports_citations;
    formCard.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth', block: 'start' });
    (p.needs_key ? key : model).focus();
  }

  function loadList() {
    return asyncSection(listEl, () => store.getProviders(true), (list) => list.length ? dataTable([
      { key: 'name', label: 'Name', render: (p) => h('div', null, h('div', { class: 'cell-main' }, p.name), h('div', { class: 'cell-sub' }, kindLabel(p.kind))) },
      { key: 'model', label: 'Model', render: (p) => h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, h('code', null, p.model), btn('Change', { size: 'xs', kind: 'ghost', iconName: 'edit', onClick: () => modelPicker(p, loadList) })) },
      { key: 'has_key', label: 'Key', render: (p) => (p.has_key ? badge('Saved', 'ok') : badge(p.kind === 'ollama' ? 'Not needed' : 'No key', p.kind === 'ollama' ? '' : 'warn')) },
      { key: 'web_search', label: 'Web search', render: (p) => (p.web_search ? badge('On', 'accent') : h('span', { class: 'faint' }, 'Off')) },
      { key: 'base_url', label: 'Base URL', render: (p) => (p.base_url ? h('span', { class: 'small muted break' }, p.base_url) : h('span', { class: 'faint small' }, 'Default')) },
      { key: 'actions', label: '', sortable: false, filter: false, render: (p) => h('div', { class: 'row', style: { justifyContent: 'flex-end', flexWrap: 'nowrap' } },
        btn('Test', { size: 'xs', iconName: 'flask', onClick: () => testProvider(p) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', title: `Delete ${p.name}`, onClick: async () => {
          if (!(await confirmDialog(`Delete ${p.name}? Its saved key is removed too. Past visibility results stay.`, { title: 'Delete provider?' }))) return;
          await DEL(`/providers/${p.id}`);
          toast('Provider deleted', { type: 'success' });
          loadList();
        } })) },
    ], list, { filter: list.length > 6, label: 'AI providers' }) : empty({ iconName: 'providers', title: 'No providers yet', text: 'Pick a preset above or fill in the form.', compact: true }));
  }

  root.appendChild(h('div', { class: 'stack' },
    card({ title: 'Presets', sub: 'Start from a known provider', body: presetsEl }),
    h('div', { class: 'grid g-main-side', style: { alignItems: 'start' } }, card({ title: 'Your providers', flush: true, body: listEl }), formCard)));
  asyncSection(presetsEl, () => GET('/providers/presets'), (presets) => presets.length ? h('div', { class: 'grid g-auto' }, presets.map((p) => h('div', { class: 'card preset', style: { boxShadow: 'none' } },
    h('div', { class: 'preset-top' }, h('span', { class: 'p-avatar', 'aria-hidden': 'true' }, (p.name || p.kind).slice(0, 1).toUpperCase()),
      h('div', { class: 'grow' }, h('div', { style: { fontWeight: 600 } }, p.name), h('div', { class: 'small muted ellipsis' }, p.default_model))),
    h('div', { class: 'row' }, p.needs_key ? badge('API key', 'outline') : badge('No key needed', 'ok'), p.supports_citations ? badge('Citations', 'accent', 'Returns sources with answers') : null),
    h('div', null, btn('Use preset', { size: 'sm', iconName: 'arrowRight', onClick: () => usePreset(p) })))))
    : empty({ title: 'No presets', compact: true }), { skeleton: () => loadingBlocks(4) });
  loadList();
}

async function testProvider(p) {
  const res = await POST(`/providers/${p.id}/test`);
  modal({ title: `Test: ${p.name}`, body: h('div', { class: 'stack' },
    h('div', { class: 'row' }, res.ok ? badge('Working', 'ok') : badge('Failed', 'bad'), h('span', { class: 'muted' }, 'Latency: '), h('b', null, fmt.ms(res.latency_ms))),
    res.error ? alertBox('error', 'Error from the provider', res.error) : null,
    res.sample ? h('div', null, h('div', { class: 'f-sec' }, h('h4', null, 'Sample answer')), h('div', { class: 'r-text', style: { whiteSpace: 'pre-wrap', padding: '12px', background: 'var(--surface-2)', borderRadius: '8px' } }, res.sample)) : null),
  actions: [btn('Close', { kind: 'primary', onClick: () => $('dialog.modal[open]').close() })] });
}

/* -------------------------------------------------------------------------
 * 7.12 MCP Hub
 * ------------------------------------------------------------------------- */

function pageMcp(ctx) {
  const tab = ['server', 'external', 'log'].includes(ctx.query.tab) ? ctx.query.tab : 'server';
  append(ctx.root,
    pageHead('MCP Hub', 'Use HEO from Claude, OpenCode or any MCP client, and connect external MCP servers to HEO.'),
    tabs([
      { id: 'server', label: 'HEO as server', render: (el) => mcpServerTab(el) },
      { id: 'external', label: 'External servers', render: (el) => mcpExternalTab(el, ctx) },
      { id: 'log', label: 'Log', render: (el) => mcpLogTab(el) },
    ], tab, (t) => replaceHash(`#/mcp?tab=${t}`), { label: 'MCP Hub' }));
}

function mcpServerTab(el) {
  const cfgEl = h('div');
  const catEl = h('div');
  el.appendChild(h('div', { class: 'stack' },
    card({ title: 'Connect a client', sub: 'Copy one of these into your MCP client’s configuration.', body: cfgEl }),
    card({ title: 'Tools HEO exposes', flush: true, body: catEl })));
  asyncSection(cfgEl, () => GET('/mcp/config'), (c) => h('div', { class: 'stack' },
    h('div', { class: 'grid g-2' },
      c.stdio_command ? h('div', { class: 'field' }, h('span', { class: 'label' }, 'Local (stdio) command'), codeBlock(c.stdio_command, { label: 'stdio', wrap: true })) : null,
      c.http_url ? h('div', { class: 'field' }, h('span', { class: 'label' }, 'HTTP endpoint'), codeBlock(c.http_url, { label: 'HTTP', wrap: true })) : null),
    c.token_hint ? alertBox('info', 'Authentication', c.token_hint) : null,
    tabs([
      { id: 'claude', label: 'Claude Desktop', render: (p) => p.appendChild(c.claude_desktop_json ? codeBlock(typeof c.claude_desktop_json === 'string' ? c.claude_desktop_json : JSON.stringify(c.claude_desktop_json, null, 2), { label: 'claude_desktop_config.json', filename: 'claude_desktop_config.json' }) : empty({ title: 'Not available', compact: true })) },
      { id: 'opencode', label: 'OpenCode', render: (p) => p.appendChild(c.opencode_json ? codeBlock(typeof c.opencode_json === 'string' ? c.opencode_json : JSON.stringify(c.opencode_json, null, 2), { label: 'opencode.json', filename: 'opencode.json' }) : empty({ title: 'Not available', compact: true })) },
    ], 'claude', null, { label: 'Client config' })));
  asyncSection(catEl, () => GET('/mcp/catalog'), (tools) => tools.length ? dataTable([
    { key: 'name', label: 'Tool', render: (t) => h('div', null, h('code', { class: 'cell-main' }, t.name), t.title ? h('div', { class: 'cell-sub' }, t.title) : null) },
    { key: 'description', label: 'Description', render: (t) => h('span', { class: 'small' }, t.description) },
    { key: 'read_only', label: 'Access', render: (t) => (t.destructive ? badge('Destructive', 'bad') : t.read_only ? badge('Read-only', 'ok') : badge('Writes', 'warn')) },
    { key: 'schema', label: '', sortable: false, filter: false, render: (t) => btn('Schema', { size: 'xs', kind: 'ghost', onClick: () => modal({ title: t.name, wide: true, body: codeBlock(pretty(t.input_schema || {}), { label: 'Input schema' }) }) }) },
  ], tools, { filterPlaceholder: 'Filter tools…', label: 'HEO MCP tools' }) : empty({ title: 'No tools', compact: true }));
}

function mcpExternalTab(el, ctx) {
  const listEl = h('div');
  const connEl = h('div');
  // Add form
  let transport = 'stdio';
  const name = input({ placeholder: 'e.g. filesystem' });
  const command = input({ placeholder: 'e.g. npx' });
  const args = chipsInput([], { placeholder: 'Argument, then Enter', label: 'argument' });
  const url = input({ type: 'url', placeholder: 'https://mcp.example.com/mcp' });
  const headers = textarea({ rows: 3, class: 'input code', placeholder: '{"Authorization": "Bearer …"}' });
  const expose = switchEl('Expose this server’s tools through HEO', false);
  const seg = h('div', { class: 'seg', role: 'group', 'aria-label': 'Transport' });
  const tFields = h('div', { class: 'stack' });
  function renderTransport() {
    $$('button', seg).forEach((b) => b.setAttribute('aria-pressed', String(b.dataset.t === transport)));
    mount(tFields, transport === 'stdio'
      ? [field('Command', command, { required: true, hint: 'HEO starts this program on this computer. Only add servers you trust.' }), field('Arguments', args)]
      : [field('URL', url, { required: true }), field('Headers (JSON)', headers, { hint: 'Optional. Sent with every request.' })]);
  }
  [['stdio', 'Local (stdio)'], ['http', 'Remote (HTTP)']].forEach(([t, l]) => seg.appendChild(h('button', { type: 'button', 'data-t': t, onclick: () => { transport = t; renderTransport(); } }, l)));
  renderTransport();
  const addBtn = btn('Add server', { kind: 'primary', iconName: 'plus', onClick: async () => {
    if (!name.value.trim()) { toast('Give the server a name', { type: 'error' }); name.focus(); return; }
    const body = { name: name.value.trim(), transport, expose: expose.input.checked };
    if (transport === 'stdio') {
      if (!command.value.trim()) { toast('Enter the command to run', { type: 'error' }); command.focus(); return; }
      body.command = command.value.trim();
      body.args = args.getValues();
    } else {
      const u = url.value.trim();
      if (!validUrl(u)) { toast('Enter the server’s full URL', { type: 'error' }); url.focus(); return; }
      body.url = u;
      if (headers.value.trim()) {
        try { body.headers = JSON.parse(headers.value); } catch (err) { toast(`Headers must be JSON: ${err.message}`, { type: 'error' }); headers.focus(); return; }
      }
    }
    await POST('/mcp/servers', body);
    toast(`Added ${body.name}`, { type: 'success' });
    name.value = ''; command.value = ''; url.value = ''; headers.value = '';
    load();
  } });

  function load() {
    return asyncSection(listEl, () => GET('/mcp/servers'), (servers) => servers.length ? dataTable([
      { key: 'name', label: 'Server', render: (sv) => h('div', null, h('div', { class: 'cell-main' }, sv.name), h('div', { class: 'cell-sub ellipsis', style: { maxWidth: '320px' } }, sv.transport === 'stdio' ? [sv.command, ...(sv.args || [])].filter(Boolean).join(' ') : sv.url)) },
      { key: 'transport', label: 'Transport', render: (sv) => badge(sv.transport, 'outline') },
      { key: 'last_status', label: 'Status', render: (sv) => (sv.last_status ? statusBadge(sv.last_status) : na('Not connected yet')) },
      { key: 'tool_count', label: 'Tools', align: 'right', render: (sv) => fmt.num(sv.tool_count, 'Connect to list tools') },
      { key: 'expose', label: 'Exposed', render: (sv) => (sv.expose ? badge('Yes', 'accent') : h('span', { class: 'faint' }, 'No')) },
      { key: 'actions', label: '', sortable: false, filter: false, render: (sv) => h('div', { class: 'row', style: { justifyContent: 'flex-end', flexWrap: 'nowrap' } },
        btn('Connect', { size: 'xs', iconName: 'zap', onClick: () => connect(sv) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', title: `Delete ${sv.name}`, onClick: async () => {
          if (!(await confirmDialog(`Remove ${sv.name} from HEO?`, { title: 'Remove server?', confirm: 'Remove' }))) return;
          await DEL(`/mcp/servers/${sv.id}`);
          toast('Server removed', { type: 'success' });
          clear(connEl);
          load();
        } })) },
    ], servers, { filter: servers.length > 6, label: 'External MCP servers' }) : empty({ iconName: 'mcp', title: 'No external servers', text: 'Add a local or remote MCP server to use its tools from HEO.', compact: true }));
  }

  async function connect(sv) {
    mount(connEl, card({ body: h('div', { class: 'row', style: { justifyContent: 'center', padding: '16px' } }, h('span', { class: 'spinner' }), h('span', { class: 'muted' }, `Connecting to ${sv.name}…`)) }));
    connEl.scrollIntoView({ block: 'nearest' });
    let res;
    try { res = await POST(`/mcp/servers/${sv.id}/connect`); } catch (err) { mount(connEl, errorBox(err, () => connect(sv))); return; }
    load();
    if (!res.ok) { mount(connEl, alertBox('error', `Could not connect to ${sv.name}`, res.error || 'No error message.')); return; }
    const tools = res.tools || [];
    mount(connEl, card({ title: `${sv.name}`, sub: `Protocol ${res.protocol_version || '—'}`, actions: [badge('Connected', 'ok'), btn('', { size: 'sm', kind: 'ghost', iconName: 'x', title: 'Close', onClick: () => clear(connEl) })],
      body: h('div', { class: 'stack' },
        res.server_info ? h('details', null, h('summary', { class: 'small muted', style: { cursor: 'pointer' } }, 'Server info'), h('div', { class: 'mt-8' }, codeBlock(pretty(res.server_info), { label: 'server_info' }))) : null,
        h('h3', null, `Tools (${tools.length})`),
        tools.length ? h('ul', { class: 'list', style: { border: '1px solid var(--border)', borderRadius: '10px' } }, tools.map((t) => h('li', null,
          h('div', { class: 'grow' }, h('code', { class: 'cell-main' }, t.name), t.description ? h('div', { class: 'small muted' }, t.description) : null),
          btn('Run', { size: 'xs', iconName: 'play', onClick: () => runToolDialog(sv, t) }))))
          : h('p', { class: 'muted' }, 'This server exposes no tools.'),
        (res.resources || []).length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, `Resources (${res.resources.length})`), h('div', { class: 'chip-list' }, res.resources.map((r) => h('span', { class: 'chip static neutral', title: r.uri }, r.name || r.uri)))) : null,
        (res.prompts || []).length ? h('div', null, h('h3', { style: { marginBottom: '8px' } }, `Prompts (${res.prompts.length})`), h('div', { class: 'chip-list' }, res.prompts.map((p) => h('span', { class: 'chip static neutral' }, p.name)))) : null) }));
  }

  el.appendChild(h('div', { class: 'stack' },
    h('div', { class: 'grid g-main-side', style: { alignItems: 'start' } },
      card({ title: 'External servers', flush: true, body: listEl }),
      card({ title: 'Add a server', body: h('div', { class: 'stack' }, field('Name', name, { required: true }), seg, tFields, expose, h('div', { class: 'form-actions', style: { marginTop: 0 } }, addBtn)) })),
    connEl));
  load();
}

function schemaSample(p) {
  if (!p || typeof p !== 'object') return null;
  if (p.default !== undefined) return p.default;
  if (Array.isArray(p.enum) && p.enum.length) return p.enum[0];
  const t = Array.isArray(p.type) ? p.type[0] : p.type;
  switch (t) {
    case 'string': return '';
    case 'integer': case 'number': return 0;
    case 'boolean': return false;
    case 'array': return [];
    case 'object': return {};
    default: return null;
  }
}
function schemaSkeleton(schema) {
  const props = (schema && schema.properties) || {};
  const req = new Set((schema && schema.required) || []);
  const keys = Object.keys(props);
  const out = {};
  for (const k of keys) if (req.has(k) || keys.length <= 8) out[k] = schemaSample(props[k]);
  return out;
}

function runToolDialog(sv, tool) {
  const ta = textarea({ rows: 10, class: 'input code', 'aria-label': 'Arguments (JSON)' });
  ta.value = pretty(schemaSkeleton(tool.input_schema));
  const out = h('div');
  const m = modal({ title: `${sv.name} · ${tool.name}`, wide: true, body: h('div', { class: 'stack' },
    tool.description ? h('p', { class: 'muted', style: { margin: 0 } }, tool.description) : null,
    tool.input_schema ? h('details', null, h('summary', { class: 'small muted', style: { cursor: 'pointer' } }, 'Input schema'), h('div', { class: 'mt-8' }, codeBlock(pretty(tool.input_schema), { label: 'JSON Schema' }))) : null,
    field('Arguments (JSON)', ta, { hint: 'Edit the values, then run. The tool runs through HEO and is written to the MCP log.' }), out),
  actions: [btn('Close', { onClick: () => m.close() }), btn('Run tool', { kind: 'primary', iconName: 'play', onClick: async () => {
    let args;
    try { args = ta.value.trim() ? JSON.parse(ta.value) : {}; } catch (err) { toast(`Arguments must be JSON: ${err.message}`, { type: 'error' }); ta.focus(); return; }
    mount(out, loading(2));
    const res = await POST(`/mcp/servers/${sv.id}/call`, { tool: tool.name, arguments: args });
    mount(out, h('div', { class: 'stack-sm' },
      h('div', { class: 'row' }, res.ok ? badge('Success', 'ok') : badge('Failed', 'bad'), h('span', { class: 'small muted' }, fmt.ms(res.ms))),
      res.error ? alertBox('error', null, res.error) : null,
      res.result != null ? codeBlock(typeof res.result === 'string' ? res.result : pretty(res.result), { label: 'Result', wrap: true }) : null));
  } })] });
}

function mcpLogTab(el) {
  const limit = select([50, 100, 200, 500].map((n) => ({ value: n, label: `Last ${n}` })), 50, { 'aria-label': 'Entries to show', style: { width: 'auto' } });
  const body = h('div');
  const load = () => asyncSection(body, () => GET(`/mcp/log${qs({ limit: limit.value })}`), (rows) => rows.length ? dataTable([
    { key: 'at', label: 'Time', defaultDir: 'desc', render: (r) => fmt.time(r.at) },
    { key: 'direction', label: 'Direction', render: (r) => badge(r.direction === 'in' ? 'Into HEO' : 'Out to server', r.direction === 'in' ? 'accent' : 'outline') },
    { key: 'server', label: 'Server', render: (r) => r.server || h('span', { class: 'faint' }, 'HEO') },
    { key: 'tool', label: 'Tool', render: (r) => h('code', null, r.tool) },
    { key: 'ok', label: 'Result', render: (r) => (r.ok ? badge('OK', 'ok') : badge('Error', 'bad')) },
    { key: 'ms', label: 'Time taken', align: 'right', render: (r) => fmt.ms(r.ms) },
    { key: 'summary', label: 'Summary', render: (r) => h('span', { class: 'small muted break' }, r.summary) },
  ], rows, { filterPlaceholder: 'Filter log…', initialSort: { key: 'at', dir: 'desc' }, label: 'MCP log' })
    : empty({ iconName: 'list', title: 'No MCP activity yet', text: 'Calls from MCP clients into HEO, and from HEO to external servers, are logged here.', compact: true }));
  limit.addEventListener('change', load);
  el.appendChild(card({ title: 'MCP activity', actions: [limit, btn('Refresh', { size: 'sm', iconName: 'refresh', onClick: () => load() })], flush: true, body }));
  load();
}

/* -------------------------------------------------------------------------
 * 7.13 Automations
 * ------------------------------------------------------------------------- */

const AUTOMATION_STEPS = [
  { id: 'crawl', label: 'Crawl the site', desc: 'Runs a full crawl and technical audit' },
  { id: 'audit_report', label: 'Save an audit report', desc: 'Writes the latest findings report' },
  { id: 'llms', label: 'Regenerate llms.txt', desc: 'From the newest finished crawl' },
  { id: 'ai_access', label: 'Check AI crawler access', desc: 'Re-reads robots.txt for AI bots' },
  { id: 'visibility', label: 'Run AI visibility', desc: 'Asks the site’s saved prompts to the providers you pick' },
  { id: 'rank_check', label: 'Check rankings', desc: 'All saved keywords via DataForSEO or SerpApi (uses your quota)' },
  { id: 'cwv', label: 'Measure Core Web Vitals', desc: 'Home page, mobile, via PageSpeed Insights' },
  { id: 'keyword_data', label: 'Refresh keyword volumes', desc: 'Search volume, CPC and difficulty from DataForSEO' },
  { id: 'backlinks', label: 'Refresh backlinks', desc: 'Backlinks and new/lost links from DataForSEO (uses your quota)' },
  { id: 'link_monitor', label: 'Check monitored links', desc: 'Free: confirms known linking pages still link to you' },
  { id: 'alerts', label: 'Check alerts', desc: 'Records rank drops, score drops, lost links and AI visibility changes' },
  { id: 'client_report', label: 'Save client reports', desc: 'Writes an HTML progress report for each client of this site' },
  { id: 'brand_mentions', label: 'Scan brand mentions', desc: 'Searches the web for your brand via DataForSEO or SerpApi (uses your quota)' },
  { id: 'deliver_report', label: 'Send the site report', desc: 'Emails or posts the digest to your report destinations' },
];

async function automationDialog(existing, onSaved) {
  const [sites, providers] = await Promise.all([store.getSites(), store.getProviders().catch(() => [])]);
  if (!existing && !sites.length) { toast('Add a site before creating an automation', { type: 'error', action: { label: 'Add site', run: () => go('#/sites?new=1') } }); return; }
  const name = input({ placeholder: 'e.g. Weekly health check', value: existing ? existing.name : '' });
  const siteSel = siteSelect(sites, existing ? existing.site_id : (store.lastSite() || (sites[0] && sites[0].id)), { disabled: !!existing });
  const every = input({ type: 'number', min: 1, max: 8760, value: existing ? existing.every_hours : 24, style: { width: '120px' } });
  const stepSet = new Set(existing ? existing.steps : ['crawl', 'audit_report']);
  const stepEls = AUTOMATION_STEPS.map((sp) => {
    const sw = switchEl(h('span', null, h('span', { style: { fontWeight: 560 } }, sp.label), h('span', { class: 'small muted' }, ` — ${sp.desc}`)), stepSet.has(sp.id), { value: sp.id });
    sw.input.addEventListener('change', updateProv);
    return sw;
  });
  const provWrap = h('div');
  const provBoxes = providers.map((p) => checkbox(`${p.name} (${p.model})`, true, { value: p.id }));
  const enabled = switchEl('Enabled', existing ? existing.enabled : true);
  function updateProv() {
    const vis = stepEls.find((x) => x.input.value === 'visibility').input.checked;
    mount(provWrap, vis && !existing ? field('Providers for AI visibility', providers.length ? h('div', { class: 'stack-sm' }, provBoxes) : h('div', { class: 'small muted' }, 'No providers yet. ', h('a', { href: '#/providers' }, 'Add one'), ' first.')) : null);
  }
  updateProv();
  const m = modal({ title: existing ? `Edit ${existing.name}` : 'New automation', body: h('div', { class: 'stack' },
    field('Name', name, { required: true }),
    field('Site', siteSel, { hint: existing ? 'The site of an automation cannot be changed.' : null }),
    h('div', { class: 'field' }, h('span', { class: 'label' }, 'Steps'), h('div', { class: 'stack-sm' }, stepEls)),
    provWrap,
    field('Run every (hours)', every, { hint: '24 = daily, 168 = weekly.' }),
    existing ? null : enabled),
  actions: [btn('Cancel', { onClick: () => m.close() }), btn(existing ? 'Save' : 'Create automation', { kind: 'primary', onClick: async () => {
    const steps = stepEls.filter((x) => x.input.checked).map((x) => x.input.value);
    const hours = parseInt(every.value, 10);
    if (!name.value.trim()) { toast('Give the automation a name', { type: 'error' }); name.focus(); return; }
    if (!steps.length) { toast('Turn on at least one step', { type: 'error' }); return; }
    if (!(hours >= 1)) { toast('Run every 1 hour or more', { type: 'error' }); every.focus(); return; }
    if (existing) {
      await PUT(`/automations/${existing.id}`, { name: name.value.trim(), steps, every_hours: hours });
      toast('Automation saved', { type: 'success' });
    } else {
      const body = { name: name.value.trim(), site_id: Number(siteSel.value), steps, every_hours: hours, enabled: enabled.input.checked };
      if (steps.includes('visibility')) {
        body.provider_ids = provBoxes.filter((b) => b.input.checked).map((b) => Number(b.input.value));
        if (!body.provider_ids.length) { toast('Pick at least one provider for the AI visibility step', { type: 'error' }); return; }
      }
      await POST('/automations', body);
      toast('Automation created', { type: 'success' });
    }
    m.close();
    onSaved();
  } })] });
}

async function pageAutomations(ctx) {
  const root = ctx.root;
  const body = h('div');
  append(root, pageHead('Automations', 'Run crawls, reports, llms.txt, AI access checks and visibility runs on a schedule, while HEO is running.', [
    btn('New automation', { kind: 'primary', iconName: 'plus', onClick: () => automationDialog(null, load) }),
  ]), body);
  const load = () => asyncSection(body, () => Promise.all([GET('/automations'), store.getSites()]).then(([a]) => a), (list) => {
    if (!list.length) return card({ body: empty({ iconName: 'automations', title: 'No automations yet', text: 'Schedule a weekly crawl and report, or a daily AI visibility check.', action: btn('Create an automation', { kind: 'primary', iconName: 'plus', onClick: () => automationDialog(null, load) }) }) });
    return card({ flush: true, body: dataTable([
      { key: 'name', label: 'Automation', render: (a) => h('div', null, h('div', { class: 'cell-main' }, a.name), h('div', { class: 'cell-sub' }, store.siteLabel(a.site_id))) },
      { key: 'steps', label: 'Steps', value: (a) => (a.steps || []).join(' '), render: (a) => h('div', { class: 'chip-list' }, (a.steps || []).map((sp) => h('span', { class: 'chip static neutral', title: (AUTOMATION_STEPS.find((x) => x.id === sp) || {}).label }, sp))) },
      { key: 'every_hours', label: 'Every', align: 'right', render: (a) => (a.every_hours % 24 === 0 ? `${a.every_hours / 24} d` : `${a.every_hours} h`) },
      { key: 'next_run_at', label: 'Next run', render: (a) => (a.enabled ? fmt.time(a.next_run_at) : h('span', { class: 'faint' }, 'Paused')) },
      { key: 'last_run_at', label: 'Last run', render: (a) => h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, fmt.time(a.last_run_at), a.last_status ? statusBadge(a.last_status) : null) },
      { key: 'enabled', label: 'On', render: (a) => {
        const sw = switchEl(null, a.enabled, { 'aria-label': `Enable ${a.name}` });
        sw.input.addEventListener('change', async () => {
          try { await PUT(`/automations/${a.id}`, { enabled: sw.input.checked }); a.enabled = sw.input.checked; toast(a.enabled ? 'Automation enabled' : 'Automation paused', { type: 'success' }); load(); } catch (err) { sw.input.checked = !sw.input.checked; toastError(err); }
        });
        return sw;
      } },
      { key: 'actions', label: '', sortable: false, filter: false, render: (a) => h('div', { class: 'row', style: { justifyContent: 'flex-end', flexWrap: 'nowrap' } },
        btn('Run now', { size: 'xs', iconName: 'play', onClick: async () => { const r = await POST(`/automations/${a.id}/run`); toast(`Started run #${r.run_id} of ${a.name}`, { type: 'success', action: { label: 'History', run: () => automationHistory(a) } }); } }),
        btn('History', { size: 'xs', kind: 'ghost', iconName: 'list', onClick: () => automationHistory(a) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'edit', title: `Edit ${a.name}`, onClick: () => automationDialog(a, load) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', title: `Delete ${a.name}`, onClick: async () => {
          if (!(await confirmDialog(`Delete ${a.name}? Its run history is removed too.`, { title: 'Delete automation?' }))) return;
          await DEL(`/automations/${a.id}`);
          toast('Automation deleted', { type: 'success' });
          load();
        } })) },
    ], list, { filterPlaceholder: 'Filter automations…', label: 'Automations' }) });
  });
  await load();
  if (ctx.query.new) { replaceHash('#/automations'); automationDialog(null, load); }
  ctx.on('automation_run', debounce(() => { if (ctx.alive()) load(); }, 500));
}

function automationHistory(a) {
  const body = h('div');
  const m = modal({ title: `History: ${a.name}`, wide: true, body, actions: [btn('Refresh', { iconName: 'refresh', onClick: () => load() }), btn('Close', { kind: 'primary', onClick: () => m.close() })] });
  const load = () => asyncSection(body, () => GET(`/automations/${a.id}/runs`), (runs) => runs.length ? h('div', null, runs.map((r, i) => h('details', { class: 'finding', open: i === 0 },
    h('summary', null, h('span', { class: 'chev' }, icon('chevron', 14)), h('strong', null, `Run #${r.id}`), statusBadge(r.status),
      h('span', { class: 'small muted grow' }, fmt.date(r.started_at)), h('span', { class: 'small muted' }, fmt.duration(r.started_at, r.finished_at))),
    h('div', { style: { padding: '0 16px 16px' } }, (r.log || []).length ? codeBlock(r.log.join('\n'), { label: 'Log', wrap: true, maxHeight: '320px' }) : h('p', { class: 'muted small' }, 'No log lines.')))))
    : empty({ iconName: 'list', title: 'No runs yet', text: 'Press Run now or wait for the schedule.', compact: true }));
  load();
  const off = bus.on('automation_run', (ev) => { if (ev.automation_id === a.id && body.isConnected) load(); });
  m.el.addEventListener('close', off);
}

/* -------------------------------------------------------------------------
 * 7.20 Stage 2: Integrations, Performance (Core Web Vitals), Rank Tracker,
 *      Search & Traffic (Search Console, GA4, Bing), Crawl comparison
 * ------------------------------------------------------------------------- */

const RATING_CLS = { good: 'ok', 'needs-improvement': 'warn', poor: 'bad' };
const RATING_LABEL = { good: 'Good', 'needs-improvement': 'Needs work', poor: 'Poor' };

async function pageIntegrations(ctx) {
  append(ctx.root, pageHead('Integrations', 'Connect data providers with your own keys. Keys are stored encrypted on this computer. Nothing here is active until you connect it, and HEO never fills gaps with made-up data.'));
  const area = h('div', { class: 'stack' });
  ctx.root.appendChild(area);
  const load = async () => {
    mount(area, loadingBlocks(3));
    let list;
    try { list = await GET('/integrations'); } catch (err) { mount(area, errorBox(err, load)); return; }
    mount(area, h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(340px, 1fr))', alignItems: 'start' } }, list.map((it) => integrationCard(it, load))));
  };
  ctx.on('integration', () => load());
  await load();
}

function integrationCard(it, reload) {
  const inputs = {};
  const fields = (it.fields || []).map((f) => {
    const el = input({ type: f.secret ? 'password' : 'text', placeholder: f.set ? (f.secret ? 'Saved — type to replace' : '') : '', value: f.value || '', autocomplete: 'off' });
    inputs[f.name] = el;
    return field(f.label, el);
  });
  const status = it.connected ? badge('Connected', 'ok') : (it.configured ? badge('Saved, not signed in', 'warn') : badge('Not connected', ''));
  const actions = [];
  if (fields.length) {
    const save = btn('Save', { kind: 'primary', size: 'sm', iconName: 'check' });
    save.addEventListener('click', () => runBusy(save, async () => {
      const body = {};
      for (const [k, el] of Object.entries(inputs)) { if (el.value.trim() !== '' || !el.placeholder.startsWith('Saved')) body[k] = el.value.trim(); }
      await PUT(`/integrations/${it.name}`, body);
      toast(`${it.title} saved`, { type: 'success' });
      reload();
    }));
    actions.push(save);
  }
  if (it.name === 'google' && it.configured) {
    const g = btn(it.connected ? 'Reconnect Google' : 'Connect Google', { kind: it.connected ? '' : 'primary', size: 'sm', iconName: 'link' });
    g.addEventListener('click', () => runBusy(g, async () => {
      const r = await POST('/integrations/google/auth-url');
      window.open(r.auth_url, '_blank', 'noopener');
      toast('Finish signing in with Google in the new window. This page updates when it is done.', { type: 'info', timeout: 8000 });
    }));
    actions.push(g);
  }
  const testBtn = btn('Test', { size: 'sm', iconName: 'activity' });
  const result = h('div');
  testBtn.addEventListener('click', () => runBusy(testBtn, async () => {
    const r = await POST(`/integrations/${it.name}/test`);
    mount(result, alertBox(r.ok ? 'ok' : 'error', r.ok ? 'Working' : 'Not working', r.message));
  }));
  actions.push(testBtn);
  if (fields.length && (it.configured || it.connected)) {
    actions.push(btn('Remove', { size: 'sm', kind: 'ghost', iconName: 'trash', onClick: async () => {
      if (!(await confirmDialog(`Remove the saved ${it.title} credentials from HEO?`, { confirm: 'Remove' }))) return;
      await DEL(`/integrations/${it.name}`); toast(`${it.title} removed`, { type: 'success' }); reload();
    } }));
  }
  return card({ title: it.title, actions: status, body: h('div', { class: 'stack-sm' },
    h('p', { class: 'small' }, it.gives),
    h('div', { class: 'small muted' }, it.help),
    h('div', { class: 'small' }, h('strong', null, 'Cost: '), it.cost),
    ...fields,
    h('div', { class: 'row' }, actions),
    result) });
}

/* Performance: Core Web Vitals ------------------------------------------- */

function pagePerformance(ctx) {
  const strategy = select([{ value: 'mobile', label: 'Mobile' }, { value: 'desktop', label: 'Desktop' }], ctx.query.strategy || 'mobile', { 'aria-label': 'Device', style: { width: 'auto' } });
  const source = select([{ value: 'auto', label: 'PageSpeed Insights, then local Lighthouse' }, { value: 'pagespeed', label: 'PageSpeed Insights only' }, { value: 'lighthouse', label: 'Local Lighthouse only' }], 'auto', { 'aria-label': 'Data source', style: { width: 'auto' } });
  const historyEl = h('div');
  append(ctx.root,
    pageHead('Performance', 'Core Web Vitals from real Chrome users (CrUX) plus a Lighthouse lab run, with the fixes that save the most time.'),
    urlTool(ctx, {
      route: '#/performance', button: 'Measure', busyText: 'Running PageSpeed Insights (this can take 20–60 seconds)…',
      extras: () => ({ nodes: [h('label', { class: 'small muted' }, 'Device'), strategy, h('label', { class: 'small muted' }, 'Source'), source], values: () => ({ strategy: strategy.value, source: source.value }) }),
      run: (url, x) => POST('/cwv', { url, ...x }).then((r) => { loadHistory(); return r; }),
      render: (r) => cwvView(r),
      intro: introCard('activity', 'Measure Core Web Vitals', 'Field data shows what real visitors experienced over the last 28 days. Lab data is a single simulated load you can use to debug.', ['LCP', 'INP', 'CLS', 'FCP', 'TTFB', 'Lighthouse']),
    }),
    h('div', { class: 'mt-16' }, card({ title: 'Recent measurements', flush: true, body: historyEl })));
  async function loadHistory() {
    try {
      const rows = await GET('/cwv');
      if (!ctx.alive()) return;
      mount(historyEl, rows.length ? dataTable([
        { key: 'url', label: 'URL', render: (r) => h('a', { class: 'cell-main', href: `#/performance?url=${encodeURIComponent(r.url)}&strategy=${r.strategy}` }, r.url) },
        { key: 'strategy', label: 'Device' },
        { key: 'perf', label: 'Performance', align: 'right', value: (r) => (r.lab || {}).performance, render: (r) => scoreCell((r.lab || {}).performance) },
        { key: 'lcp', label: 'LCP (field)', align: 'right', value: (r) => (((r.field || {}).metrics || {}).LCP || {}).p75, render: (r) => metricCell(((r.field || {}).metrics || {}).LCP) },
        { key: 'inp', label: 'INP (field)', align: 'right', value: (r) => (((r.field || {}).metrics || {}).INP || {}).p75, render: (r) => metricCell(((r.field || {}).metrics || {}).INP) },
        { key: 'cls', label: 'CLS (field)', align: 'right', value: (r) => (((r.field || {}).metrics || {}).CLS || {}).p75, render: (r) => metricCell(((r.field || {}).metrics || {}).CLS) },
        { key: 'source', label: 'Source', render: (r) => h('span', { class: 'small muted' }, r.source) },
        { key: 'fetched_at', label: 'When', defaultDir: 'desc', render: (r) => fmt.time(r.fetched_at) },
      ], rows, { initialSort: { key: 'fetched_at', dir: 'desc' }, label: 'Measurements' }) : empty({ iconName: 'activity', title: 'No measurements yet', compact: true }));
    } catch (err) { mount(historyEl, errorBox(err, loadHistory)); }
  }
  loadHistory();
}

function metricCell(m) {
  if (!m) return na('No real-user data');
  const v = m.unit === 'ms' ? fmt.ms(m.p75) : String(m.p75);
  return h('span', { class: `badge ${RATING_CLS[m.rating] || ''}`, title: RATING_LABEL[m.rating] || '' }, v);
}

function cwvView(r) {
  const metrics = (r.field && r.field.metrics) || {};
  const names = { LCP: 'Largest Contentful Paint', INP: 'Interaction to Next Paint', CLS: 'Cumulative Layout Shift', FCP: 'First Contentful Paint', TTFB: 'Time to First Byte' };
  const fieldCards = Object.keys(names).map((k) => {
    const m = metrics[k];
    return h('div', { class: 'card kpi' },
      h('div', { class: 'kpi-label' }, h('strong', null, k), h('span', { class: 'small muted', style: { marginLeft: '6px' } }, names[k])),
      h('div', { class: 'kpi-value' }, m ? (m.unit === 'ms' ? fmt.ms(m.p75) : String(m.p75)) : na('No real-user data for this metric')),
      h('div', { class: 'kpi-foot' }, m ? badge(RATING_LABEL[m.rating] || m.rating, RATING_CLS[m.rating] || '') : h('span', { class: 'faint small' }, '—')));
  });
  const lab = r.lab || {};
  return h('div', { class: 'stack' },
    card({ title: 'Real users (field data)', sub: r.field_note, body: h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(190px, 1fr))' } }, fieldCards) }),
    card({ title: 'Lab run (Lighthouse)', sub: `${r.strategy} · ${r.source === 'pagespeed' ? 'PageSpeed Insights' : 'local Lighthouse'}${r.lighthouse_version ? ` · Lighthouse ${r.lighthouse_version}` : ''}`,
      body: h('div', { class: 'stack' },
        h('div', { class: 'row', style: { justifyContent: 'space-around', flexWrap: 'wrap', gap: '24px' } },
          scoreRing(lab.performance, { title: 'Performance' }), scoreRing(lab.seo, { title: 'SEO' }), scoreRing(lab.accessibility, { title: 'Accessibility' }), scoreRing(lab.best_practices, { title: 'Best practices' })),
        h('div', { class: 'row small', style: { flexWrap: 'wrap', gap: '18px', justifyContent: 'center' } },
          h('span', null, 'LCP ', h('strong', null, fmt.ms(lab.lcp_ms))), h('span', null, 'CLS ', h('strong', null, lab.cls == null ? '—' : lab.cls.toFixed(3))),
          h('span', null, 'TBT ', h('strong', null, fmt.ms(lab.tbt_ms))), h('span', null, 'FCP ', h('strong', null, fmt.ms(lab.fcp_ms))), h('span', null, 'Speed Index ', h('strong', null, fmt.ms(lab.si_ms))))) }),
    card({ title: 'Biggest opportunities', sub: 'Estimated time saved in the lab run', flush: true, body: (r.opportunities || []).length ? dataTable([
      { key: 'title', label: 'Fix', render: (o) => h('div', null, h('div', { class: 'cell-main' }, o.title), o.display ? h('div', { class: 'small muted' }, o.display) : null) },
      { key: 'savings_ms', label: 'Saves', align: 'right', defaultDir: 'desc', render: (o) => fmt.ms(o.savings_ms) },
    ], r.opportunities, { filter: false, initialSort: { key: 'savings_ms', dir: 'desc' }, label: 'Opportunities' }) : empty({ title: 'No opportunities reported', compact: true }) }),
    (r.diagnostics || []).length ? card({ title: 'Diagnostics', body: h('ul', { class: 'check-list' }, r.diagnostics.map((d) => h('li', null, h('span', { class: 'ci no' }, icon('alert', 13)), h('div', null, h('div', null, d.title), d.display ? h('div', { class: 'small muted' }, d.display) : null)))) }) : null);
}

/* Rank tracker ------------------------------------------------------------ */

async function pageRanks(ctx) {
  append(ctx.root, pageHead('Rank Tracker', 'Google positions for your keywords from DataForSEO or SerpApi, with history, SERP features and the domains you compete with. Checks use your provider quota.'));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); ranksPanel(siteId, body); });
}

function ranksPanel(siteId, el) {
  const kpis = h('div'); const tableEl = h('div'); const compEl = h('div');
  const location = input({ value: 'United States', 'aria-label': 'Location', style: { width: '180px' } });
  const device = select([{ value: 'desktop', label: 'Desktop' }, { value: 'mobile', label: 'Mobile' }], 'desktop', { 'aria-label': 'Device', style: { width: 'auto' } });
  const provider = select([{ value: '', label: 'Connected provider' }, { value: 'dataforseo', label: 'DataForSEO' }, { value: 'serpapi', label: 'SerpApi' }], '', { 'aria-label': 'Provider', style: { width: 'auto' } });
  const checkBtn = btn('Check rankings now', { kind: 'primary', iconName: 'refresh' });
  const out = h('div');
  checkBtn.addEventListener('click', () => runBusy(checkBtn, async () => {
    const r = await POST('/ranks/check', { site_id: siteId, location: location.value.trim() || 'United States', device: device.value, provider: provider.value || undefined });
    const errs = (r.results || []).filter((x) => x.error);
    mount(out, errs.length ? alertBox('warn', `${errs.length} of ${r.checked} checks failed`, errs[0].error) : alertBox('ok', `Checked ${r.checked} keywords with ${r.provider}`, r.note));
    load();
  }));
  append(el,
    card({ title: 'Check positions', body: h('div', { class: 'stack-sm' },
      h('div', { class: 'row', style: { flexWrap: 'wrap' } }, h('label', { class: 'small muted' }, 'Location'), location, h('label', { class: 'small muted' }, 'Device'), device, h('label', { class: 'small muted' }, 'Provider'), provider, checkBtn),
      h('div', { class: 'small muted' }, 'Checks every keyword saved for this site (Keywords page). Positions come from the provider; HEO never estimates them.'), out) }),
    h('div', { class: 'mt-16' }, kpis), h('div', { class: 'mt-16' }, card({ title: 'Keywords', flush: true, body: tableEl })),
    h('div', { class: 'mt-16' }, card({ title: 'Who you compete with in Google', sub: 'Domains in the top 20 of your tracked keywords', flush: true, body: compEl })));
  async function load() {
    try {
      const [ov, comp] = await Promise.all([GET(`/ranks${qs({ site_id: siteId })}`), GET(`/ranks/competitors${qs({ site_id: siteId })}`)]);
      mount(kpis, h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(160px, 1fr))' } },
        kpiCard({ label: 'Tracked', value: NF.format(ov.keywords), iconName: 'keywords' }), kpiCard({ label: 'In top 100', value: NF.format(ov.ranked), iconName: 'list' }),
        kpiCard({ label: 'Top 3', value: NF.format(ov.top3), iconName: 'zap' }), kpiCard({ label: 'Top 10', value: NF.format(ov.top10), iconName: 'activity' }),
        kpiCard({ label: 'Avg position', value: ov.avg_position == null ? na('No ranked keywords yet') : String(ov.avg_position), iconName: 'analyze' })));
      mount(tableEl, (ov.items || []).length ? dataTable([
        { key: 'keyword', label: 'Keyword', render: (k) => h('span', { class: 'cell-main' }, k.keyword) },
        { key: 'device', label: 'Device', render: (k) => h('span', { class: 'small' }, k.device) },
        { key: 'position', label: 'Position', align: 'right', value: (k) => (k.position == null ? 999 : k.position), render: (k) => (k.position == null ? h('span', { class: 'faint', title: 'Not in the top 100' }, '—') : h('strong', null, String(k.position))) },
        { key: 'change', label: 'Change', align: 'right', render: (k) => (k.change == null ? '' : k.change > 0 ? badge(`▲ ${k.change}`, 'ok') : k.change < 0 ? badge(`▼ ${-k.change}`, 'bad') : h('span', { class: 'faint' }, '=')) },
        { key: 'trend', label: 'Trend', sortable: false, render: (k) => sparkline((k.history || []).map((x) => (x.position == null ? null : 101 - x.position)), { label: 'Position trend (up is better)' }) || '' },
        { key: 'url', label: 'Ranking URL', render: (k) => (k.url ? h('a', { href: k.url, target: '_blank', rel: 'noopener noreferrer', class: 'small' }, fmt.host(k.url) + new URL(k.url).pathname) : '') },
        { key: 'serp_features', label: 'SERP features', sortable: false, render: (k) => h('div', { class: 'chip-list' }, (k.serp_features || []).slice(0, 4).map((f) => h('span', { class: 'chip static neutral' }, f.replace(/_/g, ' ')))) },
        { key: 'checked_at', label: 'Checked', render: (k) => fmt.time(k.checked_at) },
      ], ov.items, { filterPlaceholder: 'Filter keywords…', initialSort: { key: 'position', dir: 'asc' }, label: 'Rankings' })
        : empty({ iconName: 'keywords', title: 'No rank checks yet', text: 'Add keywords on the Keywords page, connect DataForSEO or SerpApi under Integrations, then press Check rankings now.', action: btn('Integrations', { href: '#/integrations' }), compact: true }));
      mount(compEl, (comp.competitors || []).length ? dataTable([
        { key: 'domain', label: 'Domain', render: (c) => h('span', { class: 'cell-main' }, c.domain) },
        { key: 'shared_keywords', label: 'Shared keywords', align: 'right', defaultDir: 'desc' },
        { key: 'avg_position', label: 'Their avg position', align: 'right' },
      ], comp.competitors, { filter: false, initialSort: { key: 'shared_keywords', dir: 'desc' }, label: 'SERP competitors' }) : empty({ title: 'Appears after your first rank check', compact: true }));
    } catch (err) { mount(tableEl, errorBox(err, load)); }
  }
  load();
}

/* Search & Traffic -------------------------------------------------------- */

async function pageAnalytics(ctx) {
  append(ctx.root, pageHead('Search & Traffic', 'Google Search Console, GA4 (including visits from AI assistants) and Bing Webmaster Tools for each site.'));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); analyticsPanel(siteId, body, ctx); });
}

async function analyticsPanel(siteId, el, ctx) {
  mount(el, loading(3));
  let ints, links;
  try { [ints, links] = await Promise.all([GET('/integrations'), GET(`/sites/${siteId}/links`)]); } catch (err) { mount(el, errorBox(err, () => analyticsPanel(siteId, el, ctx))); return; }
  const g = ints.find((i) => i.name === 'google') || {}; const b = ints.find((i) => i.name === 'bing') || {};
  if (!g.connected && !b.connected) {
    mount(el, card({ body: empty({ iconName: 'link', title: 'Connect Google or Bing first', text: 'Add your Google OAuth client and press Connect Google, or add a Bing Webmaster API key. Then link this site to its properties here.', action: btn('Open Integrations', { kind: 'primary', href: '#/integrations' }) }) }));
    return;
  }
  const linkCard = h('div');
  const tabsEl = h('div', { class: 'mt-16' });
  mount(el, linkCard, tabsEl);
  const gscSel = select([{ value: '', label: 'Loading…' }], '', { 'aria-label': 'Search Console property' });
  const gaSel = select([{ value: '', label: 'Loading…' }], '', { 'aria-label': 'GA4 property' });
  const bingSel = select([{ value: '', label: 'Loading…' }], '', { 'aria-label': 'Bing site' });
  const fill = (sel, items, cur, none) => { mount(sel, h('option', { value: '' }, none), items.map((x) => h('option', { value: x.value, selected: x.value === cur }, x.label))); };
  if (g.connected) {
    GET('/google/gsc-sites').then((l) => fill(gscSel, l.map((x) => ({ value: x.property, label: x.property })), links.gsc_property || '', 'Choose a property')).catch((e) => fill(gscSel, [], '', e.message));
    GET('/google/ga4-properties').then((l) => fill(gaSel, l.map((x) => ({ value: x.property, label: `${x.name} (${x.account})` })), links.ga4_property || '', 'Choose a property')).catch((e) => fill(gaSel, [], '', e.message));
  } else { fill(gscSel, [], '', 'Google not connected'); fill(gaSel, [], '', 'Google not connected'); }
  if (b.connected) GET('/bing/sites').then((l) => fill(bingSel, l.map((x) => ({ value: x.site_url, label: x.site_url })), links.bing_site || '', 'Choose a site')).catch((e) => fill(bingSel, [], '', e.message));
  else fill(bingSel, [], '', 'Bing not connected');
  const saveBtn = btn('Save links', { kind: 'primary', size: 'sm', iconName: 'check' });
  saveBtn.addEventListener('click', () => runBusy(saveBtn, async () => {
    links = await PUT(`/sites/${siteId}/links`, { gsc_property: gscSel.value, ga4_property: gaSel.value, bing_site: bingSel.value });
    toast('Site links saved', { type: 'success' }); renderTabs();
  }));
  mount(linkCard, card({ title: 'Link this site', sub: 'Pick which property belongs to this site', body: h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(240px, 1fr))', alignItems: 'end' } },
    field('Search Console', gscSel), field('GA4', gaSel), field('Bing Webmaster', bingSel), h('div', null, saveBtn)) }));

  function renderTabs() {
    mount(tabsEl, tabs([
      { id: 'gsc', label: 'Search Console', render: (p) => gscTab(siteId, p, !!links.gsc_property) },
      { id: 'ga4', label: 'GA4 & AI traffic', render: (p) => ga4Tab(siteId, p, !!links.ga4_property) },
      { id: 'bing', label: 'Bing', render: (p) => bingTab(siteId, p, b.connected) },
    ], ctx.query.tab || 'gsc', () => {}, { label: 'Data sources' }));
  }
  renderTabs();
}

function delta(cur, prev, { invert = false, pct = false } = {}) {
  if (cur == null || prev == null || prev === 0) return null;
  const d = pct ? (cur - prev) * 100 : ((cur - prev) / prev) * 100;
  const good = invert ? d < 0 : d > 0;
  return h('span', { class: `small ${good ? 'text-ok' : 'text-bad'}` }, `${d > 0 ? '+' : ''}${d.toFixed(1)}${pct ? ' pts' : '%'} vs previous`);
}

function gscTab(siteId, p, linked) {
  if (!linked) { append(p, empty({ title: 'Choose the Search Console property above', compact: true })); return; }
  const dim = select(['query', 'page', 'date', 'country', 'device'].map((d) => ({ value: d, label: d[0].toUpperCase() + d.slice(1) })), 'query', { 'aria-label': 'Group by', style: { width: 'auto' } });
  const days = select([7, 28, 90, 180, 365].map((d) => ({ value: d, label: `Last ${d} days` })), 28, { 'aria-label': 'Period', style: { width: 'auto' } });
  const out = h('div', { class: 'mt-16' });
  const run = async () => {
    mount(out, loading(4));
    try {
      const r = await POST('/analytics/gsc', { site_id: siteId, dimension: dim.value, days: Number(days.value), limit: 500 });
      const t = r.totals || {}; const pv = r.previous_totals || {};
      mount(out, h('div', { class: 'stack' },
        h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))' } },
          kpiCard({ label: 'Clicks', value: fmt.num(t.clicks), iconName: 'zap', foot: delta(t.clicks, pv.clicks) }),
          kpiCard({ label: 'Impressions', value: fmt.num(t.impressions), iconName: 'visibility', foot: delta(t.impressions, pv.impressions) }),
          kpiCard({ label: 'CTR', value: fmt.pct(t.ctr), iconName: 'activity', foot: delta(t.ctr, pv.ctr, { pct: true }) }),
          kpiCard({ label: 'Avg position', value: t.position == null ? na() : t.position.toFixed(1), iconName: 'analyze', foot: delta(t.position, pv.position, { invert: true }) })),
        h('div', { class: 'small muted' }, `${r.start} to ${r.end}, compared with ${r.previous.start} to ${r.previous.end}. ${r.source}.`),
        card({ flush: true, body: dataTable([
          { key: 'key', label: dim.value[0].toUpperCase() + dim.value.slice(1), render: (x) => h('span', { class: 'cell-main' }, x.key) },
          { key: 'clicks', label: 'Clicks', align: 'right', defaultDir: 'desc', render: (x) => fmt.num(x.clicks) },
          { key: 'prev_clicks', label: 'Before', align: 'right', render: (x) => (x.prev_clicks == null ? h('span', { class: 'faint' }, 'new') : fmt.num(x.prev_clicks)) },
          { key: 'impressions', label: 'Impressions', align: 'right', render: (x) => fmt.num(x.impressions) },
          { key: 'ctr', label: 'CTR', align: 'right', render: (x) => fmt.pct(x.ctr) },
          { key: 'position', label: 'Position', align: 'right', render: (x) => (x.position == null ? '' : x.position.toFixed(1)) },
        ], r.rows || [], { filterPlaceholder: 'Filter…', initialSort: { key: 'clicks', dir: 'desc' }, label: 'Search Console rows' }) })));
    } catch (err) { mount(out, errorBox(err, run)); }
  };
  dim.addEventListener('change', run); days.addEventListener('change', run);
  append(p, h('div', { class: 'row' }, h('label', { class: 'small muted' }, 'Group by'), dim, days), out);
  run();
}

function ga4Tab(siteId, p, linked) {
  if (!linked) { append(p, empty({ title: 'Choose the GA4 property above', compact: true })); return; }
  const days = select([7, 28, 90, 180, 365].map((d) => ({ value: d, label: `Last ${d} days` })), 28, { 'aria-label': 'Period', style: { width: 'auto' } });
  const out = h('div', { class: 'mt-16' });
  const run = async () => {
    mount(out, loading(4));
    try {
      const r = await POST('/analytics/ga4', { site_id: siteId, days: Number(days.value) });
      mount(out, h('div', { class: 'stack' },
        h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))' } },
          kpiCard({ label: 'Sessions', value: fmt.num(r.sessions), iconName: 'activity' }),
          kpiCard({ label: 'From AI assistants', value: fmt.num(r.ai_sessions), iconName: 'sparkle', foot: h('span', { class: 'small muted' }, `${fmt.pct(r.ai_share)} of all sessions`) })),
        h('div', { class: 'grid g-main-side', style: { alignItems: 'start' } },
          card({ title: 'AI assistants sending visitors', body: barChart((r.ai_by_assistant || []).map((a) => ({ label: a.assistant, value: a.sessions, highlight: true }))) }),
          card({ title: 'Daily AI sessions', body: sparkline((r.ai_daily || []).map((d) => d.sessions), { width: 320, height: 80, label: 'AI sessions per day' }) || empty({ title: 'Not enough days with AI visits', compact: true }) })),
        card({ title: 'Pages AI assistants send people to', flush: true, body: (r.ai_landing_pages || []).length ? dataTable([
          { key: 'page', label: 'Landing page', render: (x) => h('span', { class: 'cell-main' }, x.page) },
          { key: 'sessions', label: 'Sessions', align: 'right', defaultDir: 'desc', render: (x) => fmt.num(x.sessions) },
        ], r.ai_landing_pages, { filter: false, initialSort: { key: 'sessions', dir: 'desc' }, label: 'AI landing pages' }) : empty({ title: 'No AI referral visits in this period', compact: true }) }),
        card({ title: 'All sources', flush: true, body: dataTable([
          { key: 'source', label: 'Source', render: (x) => h('span', { class: 'cell-main' }, x.source, x.ai_assistant ? h('span', { class: 'badge accent', style: { marginLeft: '6px' } }, x.ai_assistant) : null) },
          { key: 'medium', label: 'Medium' },
          { key: 'sessions', label: 'Sessions', align: 'right', defaultDir: 'desc', render: (x) => fmt.num(x.sessions) },
          { key: 'engaged_sessions', label: 'Engaged', align: 'right', render: (x) => fmt.num(x.engaged_sessions) },
          { key: 'key_events', label: 'Key events', align: 'right', render: (x) => fmt.num(x.key_events) },
        ], r.sources || [], { filterPlaceholder: 'Filter sources…', initialSort: { key: 'sessions', dir: 'desc' }, label: 'Traffic sources' }) }),
        h('div', { class: 'small muted' }, r.note)));
    } catch (err) { mount(out, errorBox(err, run)); }
  };
  days.addEventListener('change', run);
  append(p, h('div', { class: 'row' }, days), out);
  run();
}

function bingTab(siteId, p, connected) {
  if (!connected) { append(p, empty({ title: 'Add a Bing Webmaster API key under Integrations', action: btn('Integrations', { href: '#/integrations' }), compact: true })); return; }
  const out = h('div');
  const run = async () => {
    mount(out, loading(3));
    try {
      const r = await POST('/analytics/bing', { site_id: siteId });
      mount(out, h('div', { class: 'stack' }, h('div', { class: 'small muted' }, `${r.site_url} · ${r.source}`), card({ flush: true, body: dataTable([
        { key: 'key', label: 'Query', render: (x) => h('span', { class: 'cell-main' }, x.key) },
        { key: 'clicks', label: 'Clicks', align: 'right', defaultDir: 'desc', render: (x) => fmt.num(x.clicks) },
        { key: 'impressions', label: 'Impressions', align: 'right', render: (x) => fmt.num(x.impressions) },
        { key: 'ctr', label: 'CTR', align: 'right', render: (x) => fmt.pct(x.ctr) },
        { key: 'position', label: 'Avg position', align: 'right' },
      ], r.rows || [], { filterPlaceholder: 'Filter queries…', initialSort: { key: 'clicks', dir: 'desc' }, label: 'Bing queries' }) })));
    } catch (err) { mount(out, errorBox(err, run)); }
  };
  append(p, out); run();
}

/* Crawl comparison ---------------------------------------------------------- */

async function pageCompare(ctx) {
  ctx.crumbs([{ label: 'Crawler', href: '#/crawls' }, { label: 'Compare crawls' }]);
  append(ctx.root, pageHead('Compare crawls', 'What got fixed, what is new, and which pages changed between two crawls of the same site.'));
  const crawls = (await GET('/crawls')).filter((c) => c.status === 'done' || c.status === 'cancelled');
  await store.getSites();
  if (crawls.length < 2) { append(ctx.root, card({ body: empty({ iconName: 'crawl', title: 'You need two finished crawls of a site', text: 'Crawl the site again after making changes, then compare.', action: btn('Crawler', { href: '#/crawls', kind: 'primary' }) }) })); return; }
  const after = Number(ctx.query.after) || crawls[0].id;
  const afterCrawl = crawls.find((c) => c.id === after) || crawls[0];
  const sameSite = crawls.filter((c) => c.site_id === afterCrawl.site_id);
  const before = Number(ctx.query.before) || (sameSite.find((c) => c.id < afterCrawl.id) || sameSite[sameSite.length - 1]).id;
  const opt = (c) => ({ value: c.id, label: `#${c.id} · ${store.siteLabel(c.site_id)} · ${fmt.date(c.started_at)} · score ${c.score ?? '—'}` });
  const bSel = select(crawls.map(opt), before, { 'aria-label': 'Before' }); const aSel = select(crawls.map(opt), afterCrawl.id, { 'aria-label': 'After' });
  const out = h('div', { class: 'mt-16' });
  const run = async () => {
    replaceHash(`#/compare?before=${bSel.value}&after=${aSel.value}`);
    mount(out, loading(4));
    try {
      const r = await GET(`/crawls/compare${qs({ before: bSel.value, after: aSel.value })}`);
      const ch = r.score_change;
      mount(out, h('div', { class: 'stack' },
        h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))' } },
          kpiCard({ label: 'Health score', value: `${r.before.score ?? '—'} → ${r.after.score ?? '—'}`, iconName: 'activity', foot: ch == null ? null : h('span', { class: ch >= 0 ? 'text-ok small' : 'text-bad small' }, `${ch >= 0 ? '+' : ''}${ch}`) }),
          kpiCard({ label: 'Fixed', value: NF.format(r.fixed.length), iconName: 'check' }), kpiCard({ label: 'New issues', value: NF.format(r.new.length), iconName: 'alert' }),
          kpiCard({ label: 'Pages added / removed', value: `${r.pages_added.length} / ${r.pages_removed.length}`, iconName: 'pages' })),
        tabs([
          { id: 'new', label: 'New issues', count: r.new.length, render: (p) => append(p, card({ body: findingsView(r.new, { emptyText: 'No new issues.' }) })) },
          { id: 'fixed', label: 'Fixed', count: r.fixed.length, render: (p) => append(p, card({ body: findingsView(r.fixed, { emptyText: 'Nothing fixed between these crawls.' }) })) },
          { id: 'pages', label: 'Pages', count: r.pages_added.length + r.pages_removed.length + r.status_changed.length, render: (p) => append(p, card({ body: h('div', { class: 'stack-sm' },
            h('h4', null, 'Added'), r.pages_added.length ? h('ul', null, r.pages_added.map((u) => h('li', { class: 'small' }, u))) : h('div', { class: 'faint small' }, 'None'),
            h('h4', null, 'Removed'), r.pages_removed.length ? h('ul', null, r.pages_removed.map((u) => h('li', { class: 'small' }, u))) : h('div', { class: 'faint small' }, 'None'),
            h('h4', null, 'Status changed'), r.status_changed.length ? h('ul', null, r.status_changed.map((x) => h('li', { class: 'small' }, `${x.url}: ${x.before} → ${x.after}`))) : h('div', { class: 'faint small' }, 'None')) })) },
        ], 'new', () => {}, { label: 'Comparison' })));
    } catch (err) { mount(out, errorBox(err, run)); }
  };
  bSel.addEventListener('change', run); aSel.addEventListener('change', run);
  append(ctx.root, card({ body: h('div', { class: 'grid', style: { gridTemplateColumns: '1fr 1fr', alignItems: 'end' } }, field('Before', bSel), field('After', aSel)) }), out);
  run();
}

/* -------------------------------------------------------------------------
 * 7.14 Settings
 * ------------------------------------------------------------------------- */

async function pageSettings(ctx) {
  const root = ctx.root;
  append(root, pageHead('Settings', 'Preferences for this HEO installation.'));
  const formEl = h('div');
  const aboutEl = h('div');
  const themeCard = card({ title: 'Appearance', sub: 'Follows your system unless you pick one.', body: themePicker() });
  root.appendChild(h('div', { class: 'grid g-main-side', style: { alignItems: 'start' } },
    h('div', { class: 'stack' }, card({ title: 'General', body: formEl }), themeCard),
    h('div', { class: 'stack' }, card({ title: 'About', body: aboutEl }), card({ title: 'Keyboard', body: h('div', { class: 'stack-sm' },
      h('div', { class: 'shortcut-list' },
        h('span', null, 'Command palette'), h('span', { class: 'keys' }, h('kbd', null, isMac() ? '⌘' : 'Ctrl'), h('kbd', null, 'K')),
        h('span', null, 'Search this page'), h('span', { class: 'keys' }, h('kbd', null, '/')),
        h('span', null, 'Go to a page'), h('span', { class: 'keys' }, h('kbd', null, 'g'), h('kbd', null, 'o/s/c/a/g/m…'))),
      h('div', null, btn('All shortcuts', { size: 'sm', iconName: 'command', onClick: showShortcuts }))) }))));

  asyncSection(formEl, () => GET('/settings'), (st) => {
    const port = input({ type: 'number', min: 1, max: 65535, value: st.api_port ?? '' });
    const ua = input({ value: st.user_agent || '', placeholder: 'HEO default' });
    const priv = switchEl('Allow private network addresses by default', !!st.allow_private_default);
    const writes = switchEl('Let MCP clients run tools that change data', !!st.mcp_allow_writes);
    const publish = switchEl('Let MCP clients publish approved changes to my websites', !!st.mcp_allow_publish);
    const save = btn('Save settings', { kind: 'primary', onClick: async () => {
      const patch = {};
      const p = parseInt(port.value, 10);
      if (port.value !== '' && p !== st.api_port) {
        if (!(p >= 1 && p <= 65535)) { toast('Port must be between 1 and 65535', { type: 'error' }); port.focus(); return; }
        patch.api_port = p;
      }
      if (ua.value.trim() !== (st.user_agent || '')) patch.user_agent = ua.value.trim();
      if (priv.input.checked !== !!st.allow_private_default) patch.allow_private_default = priv.input.checked;
      if (writes.input.checked !== !!st.mcp_allow_writes) patch.mcp_allow_writes = writes.input.checked;
      if (publish.input.checked !== !!st.mcp_allow_publish) patch.mcp_allow_publish = publish.input.checked;
      if (!Object.keys(patch).length) { toast('Nothing changed', { type: 'info', timeout: 2000 }); return; }
      const next = await PUT('/settings', patch);
      if (next && typeof next === 'object') Object.assign(st, next); else Object.assign(st, patch);
      toast(patch.api_port ? 'Saved. Restart HEO to use the new port.' : 'Settings saved', { type: 'success' });
    } });
    return h('form', { class: 'stack', onsubmit: (e) => { e.preventDefault(); save.click(); } },
      h('div', { class: 'field' }, h('span', { class: 'label' }, 'Data folder'), h('div', { class: 'row', style: { flexWrap: 'nowrap' } }, h('code', { class: 'grow break' }, st.data_dir || '—'), st.data_dir ? btn('', { size: 'xs', kind: 'ghost', iconName: 'copy', title: 'Copy path', onClick: () => copyText(st.data_dir) }) : null),
        h('div', { class: 'hint' }, 'Set when HEO starts; cannot be changed here.')),
      h('div', { class: 'grid g-2' }, field('API port', port, { hint: 'Takes effect after a restart.' }), field('Crawler user agent', ua)),
      h('div', { class: 'stack-sm' }, priv, h('div', { class: 'hint small muted' }, 'Pre-ticks “allow private” on new crawls and analyses (localhost, 10.x, 192.168.x).')),
      h('div', { class: 'stack-sm' }, writes, h('div', { class: 'hint small muted' }, 'When off, MCP clients can only use read-only HEO tools.')),
      h('div', { class: 'stack-sm' }, publish, h('div', { class: 'hint small muted' }, 'Off by default. Agents can always propose CMS changes for you to review; with this on they can also publish or roll back a change when they pass confirm=true.')),
      h('div', { class: 'form-actions', style: { marginTop: 0 } }, save), h('button', { type: 'submit', hidden: true }));
  });

  asyncSection(aboutEl, () => GET('/about'), (a) => {
    const safeLink = (u) => (typeof u === 'string' && /^https:\/\//i.test(u) ? u : null);
    const initials = String(a.author || 'H').split(/\s+/).map((x) => x[0]).join('').slice(0, 2).toUpperCase();
    const li = safeLink(a.linkedin);
    const gh = safeLink(a.github);
    return h('div', { class: 'stack' },
      h('div', { class: 'about-card' }, h('div', { class: 'about-avatar', 'aria-hidden': 'true' }, initials),
        h('div', null, h('div', { style: { fontWeight: 650, fontSize: '15px' } }, a.name || 'HEO'), h('div', { class: 'muted small' }, `Version ${a.version || '—'}`),
          a.author ? h('div', { class: 'small' }, 'Developed by ', h('strong', null, a.author)) : null)),
      (li || gh) ? h('div', { class: 'row' },
        li ? extLink(btn('LinkedIn', { size: 'sm', iconName: 'linkedin', href: li })) : null,
        gh ? extLink(btn('GitHub', { size: 'sm', iconName: 'github', href: gh })) : null) : null,
      h('dl', { class: 'dl small' },
        h('dt', null, 'Data folder'), h('dd', null, h('code', null, a.data_dir || '—')),
        h('dt', null, 'Database'), h('dd', null, h('code', null, a.db_path || '—'))));
  });
}

function extLink(a) { a.target = '_blank'; a.rel = 'noopener noreferrer'; return a; }

function themePicker() {
  const opts = [['system', 'System'], ['light', 'Light'], ['dark', 'Dark']];
  const group = h('div', { class: 'theme-picker', role: 'radiogroup', 'aria-label': 'Theme' });
  const render = () => {
    const cur = theme.pref();
    clear(group);
    opts.forEach(([v, l], i) => {
      const b = h('button', { type: 'button', role: 'radio', class: 'theme-opt', 'aria-checked': String(cur === v), tabindex: cur === v ? '0' : '-1',
        onclick: () => { theme.set(v); render(); group.querySelector('[aria-checked="true"]').focus(); },
        onkeydown: (e) => {
          const n = e.key === 'ArrowRight' || e.key === 'ArrowDown' ? 1 : e.key === 'ArrowLeft' || e.key === 'ArrowUp' ? -1 : 0;
          if (n) { e.preventDefault(); theme.set(opts[(i + n + opts.length) % opts.length][0]); render(); group.querySelector('[aria-checked="true"]').focus(); }
        } }, h('span', { class: `tp ${v}`, 'aria-hidden': 'true' }), h('span', null, l));
      group.appendChild(b);
    });
  };
  render();
  document.addEventListener('heo-theme', () => { if (group.isConnected) { const f = group.contains(document.activeElement); render(); if (f) group.querySelector('[aria-checked="true"]').focus(); } });
  return group;
}

/* =========================================================================
 * 8. Boot
 * ========================================================================= */

function boot() {
  buildNav();
  mount($('#menuBtn'), icon('menu', 18));
  mount($('.st-icon'), icon('search', 15));
  $('#kbdHint').textContent = isMac() ? '⌘ K' : 'Ctrl K';
  theme.apply();
  if (window.matchMedia) {
    const mq = matchMedia('(prefers-color-scheme: dark)');
    const onChange = () => { if (theme.pref() === 'system') theme.apply(); };
    if (mq.addEventListener) mq.addEventListener('change', onChange); else if (mq.addListener) mq.addListener(onChange);
  }
  $('#themeBtn').addEventListener('click', () => theme.toggle());
  $('#searchBtn').addEventListener('click', openPalette);
  $('#menuBtn').addEventListener('click', () => ($('#sidebar').classList.contains('open') ? closeSidebar() : openSidebar()));
  document.addEventListener('keydown', onGlobalKey);
  document.addEventListener('keydown', (e) => { if (e.key === 'Escape' && $('#sidebar').classList.contains('open')) closeSidebar(); });

  if (!getToken()) maybeShowLogin('No API token');

  // App-wide live notifications (pages add their own handlers via ctx.on).
  bus.on('crawl_done', (ev) => {
    store.getSites(true).catch(() => {});
    if (!location.hash.startsWith(`#/crawls/${ev.crawl_id}`)) toast(`Crawl #${ev.crawl_id} finished`, { type: 'success', action: { label: 'View', run: () => go(`#/crawls/${ev.crawl_id}`) } });
  });
  bus.on('visibility_done', (ev) => {
    if (!location.hash.startsWith(`#/visibility/${ev.run_id}`)) toast(`AI visibility run #${ev.run_id} finished`, { type: 'success', action: { label: 'View', run: () => go(`#/visibility/${ev.run_id}`) } });
  });
  bus.on('automation_run', (ev) => {
    const st = String(ev.status || '');
    if (/fail|error/.test(st)) toast(`Automation run #${ev.run_id} failed`, { type: 'error', action: { label: 'Open', run: () => go('#/automations') } });
    else if (/done|success|finished|ok/.test(st)) toast(`Automation run #${ev.run_id} finished`, { type: 'success' });
  });
  bus.on('log', (ev) => { if (ev.level === 'error') toast(ev.message || 'Server error', { type: 'error', title: 'HEO' }); });
  bus.connect();

  GET('/health').then((r) => { $('#ver').textContent = r && r.version ? `v${r.version}` : ''; }).catch(() => setConn('down', 'Server unreachable'));

  window.addEventListener('hashchange', router);
  router();
}

if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot);
else boot();


/* Content Studio (stage 3) ------------------------------------------------ */

async function pageContent(ctx) {
  append(ctx.root, pageHead('Content Studio', 'Analyse a page or draft against a keyword, then write briefs, outlines, drafts, rewrites and metadata with your own AI provider. Everything AI writes is saved as a draft for you to review.'));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); contentPanel(siteId, body, ctx); });
}

function contentPanel(siteId, el, ctx) {
  const t = tabs([
    { id: 'analyze', label: 'Analyse', render: (p) => contentAnalyzeTab(siteId, p) },
    { id: 'write', label: 'Write with AI', render: (p) => contentWriteTab(siteId, p) },
    { id: 'docs', label: 'Documents', render: (p) => contentDocsTab(siteId, p) },
  ], ctx.query.tab || 'analyze', () => {}, { label: 'Content studio' });
  mount(el, t.el || t);
}

function contentAnalyzeTab(siteId, p) {
  const mode = select([{ value: 'url', label: 'A live URL' }, { value: 'text', label: 'Pasted text or Markdown' }], 'url', { 'aria-label': 'What to analyse', style: { width: 'auto' } });
  const url = input({ placeholder: 'https://example.com/blog/post', 'aria-label': 'URL' });
  const text = textarea({ rows: 10, placeholder: '# Heading\n\nPaste your draft here…', 'aria-label': 'Text', hidden: true });
  const kw = input({ placeholder: 'Target keyword (optional)', 'aria-label': 'Target keyword' });
  const go = btn('Analyse', { kind: 'primary', iconName: 'analyze' });
  const out = h('div', { class: 'mt-16' });
  mode.addEventListener('change', () => { url.hidden = mode.value !== 'url'; text.hidden = mode.value === 'url'; });
  go.addEventListener('click', () => runBusy(go, async () => {
    const b = { site_id: siteId, keyword: kw.value.trim() || undefined };
    if (mode.value === 'url') { if (!url.value.trim()) { toast('Enter a URL', { type: 'error' }); return; } b.url = url.value.trim(); } else { if (!text.value.trim()) { toast('Paste some text', { type: 'error' }); return; } b.text = text.value; }
    mount(out, contentReport(await POST('/content/analyze', b)));
  }));
  append(p, card({ title: 'What to analyse', body: h('div', { class: 'stack-sm' }, h('div', { class: 'row', style: { flexWrap: 'wrap' } }, mode, kw), url, text,
    h('div', { class: 'row' }, go, h('span', { class: 'small muted' }, 'Runs on your computer. Related keywords and questions come from this site’s Keywords list; link ideas come from its latest crawl.'))) }), out);
}

function contentReport(r) {
  const sevKind = (s) => (s === 'high' ? 'bad' : s === 'medium' ? 'warn' : 'neutral');
  const k = r.keyword;
  return h('div', { class: 'stack' },
    h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(160px, 1fr))' } },
      kpiCard({ label: 'Content score', value: String(r.score), iconName: 'sparkle', foot: 'Checklist, not a ranking forecast' }),
      kpiCard({ label: 'Words', value: NF.format(r.word_count), iconName: 'file' }),
      kpiCard({ label: 'Readability (Flesch)', value: String(r.readability.flesch), iconName: 'pages' }),
      kpiCard({ label: 'Images', value: String(r.images), iconName: 'layers' })),
    card({ title: 'What to fix', body: (r.findings || []).length ? h('div', { class: 'stack-sm' }, r.findings.map((f) => h('div', { class: 'row' }, badge(f.severity, sevKind(f.severity)), h('span', null, f.text)))) : alertBox('ok', 'No issues found', 'The checks HEO runs all passed.') }),
    k ? card({ title: `Keyword “${k.keyword}”`, body: h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))' } },
      ...[['Times used', k.occurrences], ['Share of words', `${k.density_pct}%`], ['In title', k.in_title ? 'Yes' : 'No'], ['In H1', k.in_h1 ? 'Yes' : 'No'], ['In subheadings', k.in_subheadings], ['In meta description', k.in_meta_description ? 'Yes' : 'No'], ['In first 100 words', k.in_first_100_words ? 'Yes' : 'No']]
        .map(([a, b]) => h('div', null, h('div', { class: 'small muted' }, a), h('strong', null, String(b))))) }) : null,
    (r.related_keywords || []).length || (r.questions || []).length ? card({ title: 'Coverage of your keyword list', body: h('div', { class: 'stack-sm' },
      h('div', { class: 'chip-list' }, (r.related_keywords || []).map((x) => h('span', { class: `chip static ${x.covered ? 'ok' : 'neutral'}`, title: x.covered ? 'Covered' : 'Not covered yet' }, `${x.covered ? '✓ ' : ''}${x.keyword}`))),
      (r.questions || []).length ? h('div', null, h('div', { class: 'small muted' }, 'Questions'), h('ul', null, r.questions.map((q) => h('li', null, q.question, ' ', q.answered_as_heading ? badge('answered', 'ok') : badge('not answered', 'warn'))))) : null) }) : null,
    (r.internal_link_suggestions || []).length ? card({ title: 'Internal links to add', flush: true, body: dataTable([
      { key: 'url', label: 'Page', render: (x) => h('a', { href: x.url, target: '_blank', rel: 'noopener noreferrer' }, x.title || x.url) },
      { key: 'suggested_anchor', label: 'Suggested anchor' },
      { key: 'shared_terms', label: 'Shared terms', align: 'right' },
    ], r.internal_link_suggestions, { filter: false, label: 'Link suggestions' }) }) : null,
    (r.entities || []).length ? card({ title: 'Names and entities mentioned', body: h('div', { class: 'chip-list' }, r.entities.map((e) => h('span', { class: 'chip static neutral' }, `${e.entity} ×${e.mentions}`))) }) : null,
    (r.headings || []).length ? card({ title: 'Outline', body: h('div', { class: 'stack-sm' }, r.headings.map((x) => h('div', { style: { paddingLeft: `${(x.level - 1) * 16}px` } }, h('span', { class: 'faint small' }, `H${x.level} `), x.text))) }) : null);
}

function contentWriteTab(siteId, p) {
  const out = h('div', { class: 'mt-16' });
  asyncSection(p, () => store.getProviders(true), (providers) => {
    if (!providers.length) return card({ body: empty({ iconName: 'providers', title: 'Add an AI provider first', text: 'Writing uses your own OpenAI, Anthropic, Gemini, Ollama or other provider. HEO never writes with a hidden model.', action: btn('AI Providers', { kind: 'primary', href: '#/providers' }) }) });
    const kind = select([{ value: 'brief', label: 'Content brief' }, { value: 'outline', label: 'Outline' }, { value: 'draft', label: 'Full draft' }, { value: 'rewrite', label: 'Rewrite / improve' }, { value: 'metadata', label: 'Titles & meta descriptions' }, { value: 'faq', label: 'FAQ from text' }, { value: 'marketing_plan', label: '90-day marketing plan' }, { value: 'press_release', label: 'Press release' }, { value: 'pr_pitch', label: 'PR pitch email' }, { value: 'outreach_email', label: 'Outreach email' }, { value: 'social_post', label: 'Social posts' }, { value: 'newsletter', label: 'Newsletter' }, { value: 'review_reply', label: 'Reply to a customer review' }], 'brief', { 'aria-label': 'What to write', style: { width: 'auto' } });
    const prov = select(providers.map((x) => ({ value: x.id, label: `${x.name} · ${x.model}` })), providers[0].id, { 'aria-label': 'AI provider', style: { width: 'auto' } });
    const kw = input({ placeholder: 'Target keyword', 'aria-label': 'Target keyword' });
    const src = textarea({ rows: 8, placeholder: 'Brief or outline to follow, or the text to rewrite', 'aria-label': 'Source text' });
    const instr = input({ placeholder: 'Extra instruction, e.g. “shorter, for beginners”', 'aria-label': 'Instruction' });
    const pageUrl = input({ placeholder: 'Page URL (for titles & descriptions)', 'aria-label': 'Page URL' });
    const sync = () => { const k = kind.value; src.parentElement.hidden = !['draft', 'rewrite', 'faq', 'metadata', 'press_release', 'pr_pitch', 'outreach_email', 'social_post', 'newsletter', 'review_reply'].includes(k); instr.parentElement.hidden = !['rewrite', 'marketing_plan', 'press_release', 'pr_pitch', 'outreach_email', 'social_post', 'newsletter', 'review_reply'].includes(k); pageUrl.parentElement.hidden = k !== 'metadata'; };
    const go = btn('Write', { kind: 'primary', iconName: 'sparkle' });
    go.addEventListener('click', () => runBusy(go, async () => {
      const d = await POST('/content/generate', { kind: kind.value, provider_id: Number(prov.value), site_id: siteId, keyword: kw.value.trim() || undefined, source_text: src.value || undefined, instruction: instr.value.trim() || undefined, url: pageUrl.value.trim() || undefined });
      mount(out, docView(d, siteId));
      toast(`Saved as document #${d.id}`, { type: 'success' });
    }));
    setTimeout(sync); kind.addEventListener('change', sync);
    return h('div', null, card({ title: 'Write with AI', body: h('div', { class: 'stack-sm' },
      h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(220px, 1fr))' } }, field('What', kind), field('Provider', prov), field('Keyword', kw)),
      field('Source', src), field('Instruction', instr), field('Page', pageUrl),
      h('div', { class: 'row' }, go, h('span', { class: 'small muted' }, 'Uses your provider quota. The prompt tells the model not to invent facts, quotes or numbers, but always check them. HEO never sends emails or posts; you send what you approve.'))) }), out);
  });
}

function docView(d, siteId) {
  const meta = d.meta || {};
  const body = textarea({ rows: 22, value: d.body || '', 'aria-label': 'Document text', style: { fontFamily: 'var(--mono)' } });
  const title = input({ value: d.title || '', 'aria-label': 'Title' });
  const save = btn('Save version', { kind: 'primary', size: 'sm', iconName: 'check' });
  save.addEventListener('click', () => runBusy(save, async () => { await POST('/content/docs', { id: d.id, body: body.value, title: title.value, note: 'Edited in HEO' }); toast('Saved', { type: 'success' }); }));
  const html = btn('Copy as HTML', { size: 'sm', iconName: 'copy', onClick: async () => { const r = await POST('/content/html', { markdown: body.value }); copyText(r.html); } });
  const md = btn('Download .md', { size: 'sm', iconName: 'download', onClick: () => saveText(body.value, `${(title.value || 'draft').replace(/[^a-z0-9]+/gi, '-').toLowerCase()}.md`) });
  const pub = btn('Send to Publishing…', { size: 'sm', iconName: 'upload', onClick: () => go(`#/publishing?site=${siteId}&doc=${d.id}`) });
  return card({ title: `#${d.id} ${d.title}`, sub: meta.ai_generated ? `Written by ${meta.provider} (${meta.model}) · ${fmt.ago(meta.generated_at)}` : `Updated ${fmt.ago(d.updated_at)}`,
    body: h('div', { class: 'stack-sm' },
      meta.ai_generated ? alertBox('warn', 'AI-written draft', 'Check facts, add sources and your own experience before you publish it.') : null,
      d.parsed && d.parsed.titles ? h('div', { class: 'grid g-2' },
        h('div', null, h('div', { class: 'small muted' }, 'Titles'), h('ol', null, d.parsed.titles.map((x) => h('li', null, x, h('span', { class: 'faint small' }, ` ${x.length} chars`))))),
        h('div', null, h('div', { class: 'small muted' }, 'Descriptions'), h('ol', null, (d.parsed.descriptions || []).map((x) => h('li', null, x, h('span', { class: 'faint small' }, ` ${x.length} chars`)))))) : null,
      field('Title', title), body, h('div', { class: 'row', style: { flexWrap: 'wrap' } }, save, html, md, pub),
      (d.versions || []).length > 1 ? h('details', null, h('summary', { class: 'small muted' }, `${d.versions.length} versions`), h('ul', { class: 'small' }, d.versions.map((v) => h('li', null, `${fmt.ago(v.created_at)} · ${v.note} · ${v.chars} chars `, btn('Restore', { size: 'xs', kind: 'ghost', onClick: async () => { const x = await GET(`/content/versions/${v.id}`); body.value = x.body; toast('Loaded into the editor; press Save version to keep it', { type: 'info' }); } }))))) : null) });
}

function contentDocsTab(siteId, p) {
  const viewer = h('div', { class: 'mt-16' });
  const newBtn = btn('New document', { size: 'sm', iconName: 'plus', onClick: async () => { const d = await POST('/content/docs', { site_id: siteId, title: 'Untitled', body: '# Untitled\n\n' }); mount(viewer, docView(d, siteId)); reload(); } });
  const listEl = h('div');
  append(p, card({ title: 'Documents', actions: newBtn, flush: true, body: listEl }), viewer);
  const reload = () => asyncSection(listEl, () => GET(`/content/docs${qs({ site_id: siteId })}`), (docs) => docs.length ? dataTable([
    { key: 'title', label: 'Title', render: (d) => h('a', { href: '#', class: 'cell-main', onclick: async (e) => { e.preventDefault(); mount(viewer, docView(await GET(`/content/docs/${d.id}`), siteId)); } }, d.title) },
    { key: 'kind', label: 'Type', render: (d) => badge(d.kind, 'neutral') },
    { key: 'keyword', label: 'Keyword' },
    { key: 'chars', label: 'Length', align: 'right', render: (d) => NF.format(d.chars) },
    { key: 'updated_at', label: 'Updated', render: (d) => fmt.time(d.updated_at) },
    { key: 'x', label: '', sortable: false, render: (d) => btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', ariaLabel: 'Delete document', onClick: async () => { if (await confirmDialog(`Delete “${d.title}” and its versions?`)) { await DEL(`/content/docs/${d.id}`); reload(); } } }) },
  ], docs, { filterPlaceholder: 'Filter documents…', label: 'Documents' }) : empty({ iconName: 'file', title: 'No documents yet', text: 'Write something with AI or start a new document.', compact: true }));
  reload();
}

/* Backlinks ----------------------------------------------------------------- */

async function pageBacklinks(ctx) {
  append(ctx.root, pageHead('Backlinks', 'Who links to you, new and lost links, anchors, links to broken pages and the domains that link to competitors but not to you. Backlink data comes from DataForSEO; the link monitor is free.'));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); backlinksPanel(siteId, body); });
}

function backlinksPanel(siteId, el) {
  const t = tabs([
    { id: 'overview', label: 'Backlinks', render: (p) => backlinksOverview(siteId, p) },
    { id: 'gap', label: 'Competitor gap', render: (p) => backlinksGap(siteId, p) },
    { id: 'monitor', label: 'Link monitor (free)', render: (p) => linkMonitor(siteId, p) },
  ], 'overview', () => {}, { label: 'Backlinks' });
  mount(el, t.el || t);
}

function backlinksOverview(siteId, p) {
  const out = h('div');
  const refresh = btn('Refresh from DataForSEO', { kind: 'primary', iconName: 'refresh' });
  const msg = h('div');
  refresh.addEventListener('click', () => runBusy(refresh, async () => {
    const r = await POST('/backlinks/refresh', { site_id: siteId });
    mount(msg, alertBox('ok', `Saved ${r.items_saved} backlinks`, r.new_since_last == null ? 'First snapshot; new and lost links show from the next refresh.' : `${r.new_since_last} new and ${r.lost_since_last} lost since the last refresh.`));
    load();
  }));
  append(p, card({ body: h('div', { class: 'stack-sm' }, h('div', { class: 'row' }, refresh, h('span', { class: 'small muted' }, 'Paid DataForSEO call. No backlink index covers the whole web, so treat counts as a sample.')), msg) }), h('div', { class: 'mt-16' }, out));
  const linkCols = [
    { key: 'url_from', label: 'From', render: (l) => h('a', { href: l.url_from, target: '_blank', rel: 'noopener noreferrer', class: 'small' }, l.url_from) },
    { key: 'url_to', label: 'To', render: (l) => h('span', { class: 'small' }, l.url_to) },
    { key: 'anchor', label: 'Anchor', render: (l) => l.anchor || h('span', { class: 'faint' }, '(image / none)') },
    { key: 'dofollow', label: 'Follow', render: (l) => (l.dofollow ? badge('follow', 'ok') : badge('nofollow', 'neutral')) },
    { key: 'domain_from_rank', label: 'Domain rank', align: 'right' },
    { key: 'spam_score', label: 'Spam score', align: 'right', render: (l) => (l.spam_score == null ? '' : l.spam_score >= 60 ? badge(String(l.spam_score), 'bad') : String(l.spam_score)) },
    { key: 'first_seen', label: 'First seen', render: (l) => (l.first_seen ? fmt.time(l.first_seen) : '') },
  ];
  async function load() {
    try {
      const v = await GET(`/backlinks${qs({ site_id: siteId })}`);
      if (!v.has_data) { mount(out, card({ body: empty({ iconName: 'link', title: 'No backlink data yet', text: 'Connect DataForSEO under Integrations and press Refresh. Or use the free Link monitor tab for pages you already know link to you.', action: btn('Integrations', { href: '#/integrations' }) }) })); return; }
      const s = v.summary || {};
      mount(out, h('div', { class: 'stack' },
        h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(160px, 1fr))' } },
          kpiCard({ label: 'Backlinks', value: s.backlinks == null ? na() : NF.format(s.backlinks), iconName: 'link' }),
          kpiCard({ label: 'Referring domains', value: s.referring_domains == null ? na() : NF.format(s.referring_domains), iconName: 'sites' }),
          kpiCard({ label: 'Broken backlinks', value: s.broken_backlinks == null ? na() : NF.format(s.broken_backlinks), iconName: 'alert' }),
          kpiCard({ label: 'New / lost', value: `${v.new.length} / ${v.lost.length}`, iconName: 'activity', foot: 'Since previous refresh' })),
        h('div', { class: 'small muted' }, `${v.source}. Fetched ${fmt.ago(v.fetched_at)}.`),
        v.reclaim.length ? card({ title: `Reclaim ${v.reclaim.length} links to broken pages`, sub: 'Redirect these target URLs to the best live page to win the links back', flush: true, body: dataTable(linkCols.slice(0, 3), v.reclaim, { filter: false, label: 'Links to reclaim' }) }) : null,
        tabsBlock([
          { id: 'all', label: 'All', count: v.backlinks.length, rows: v.backlinks },
          { id: 'new', label: 'New', count: v.new.length, rows: v.new },
          { id: 'lost', label: 'Lost', count: v.lost.length, rows: v.lost },
          { id: 'spam', label: 'High spam score', count: v.high_spam_score.length, rows: v.high_spam_score, note: v.spam_note },
        ], linkCols),
        h('div', { class: 'grid g-2' },
          card({ title: 'Anchor text', flush: true, body: dataTable([{ key: 'anchor', label: 'Anchor' }, { key: 'links', label: 'Links', align: 'right', defaultDir: 'desc' }], v.anchors, { filter: false, initialSort: { key: 'links', dir: 'desc' }, label: 'Anchors' }) }),
          card({ title: 'Top referring domains', flush: true, body: dataTable([{ key: 'domain', label: 'Domain' }, { key: 'links', label: 'Links', align: 'right' }, { key: 'domain_rank', label: 'Rank', align: 'right', defaultDir: 'desc' }], v.top_domains, { filter: false, initialSort: { key: 'domain_rank', dir: 'desc' }, label: 'Domains' }) }))));
    } catch (err) { mount(out, errorBox(err, load)); }
  }
  load();
}

function tabsBlock(items, cols) {
  const t = tabs(items.map((x) => ({ id: x.id, label: x.label, count: x.count, render: (p) => append(p, x.note ? h('div', { class: 'small muted', style: { padding: '8px 12px' } }, x.note) : null, x.rows.length ? dataTable(cols, x.rows, { filterPlaceholder: 'Filter links…', label: x.label }) : empty({ title: 'Nothing here', compact: true })) })), 'all', () => {}, { label: 'Backlink lists' });
  return card({ flush: true, body: t.el || t });
}

function backlinksGap(siteId, p) {
  const comps = input({ placeholder: 'rival.com, another.com (empty = site competitors)', 'aria-label': 'Competitor domains' });
  const goBtn = btn('Find gap', { kind: 'primary', iconName: 'search' });
  const out = h('div', { class: 'mt-16' });
  goBtn.addEventListener('click', () => runBusy(goBtn, async () => {
    const r = await POST('/backlinks/gap', { site_id: siteId, competitors: comps.value.split(',').map((x) => x.trim()).filter(Boolean) });
    mount(out, card({ title: `${r.opportunities.length} domains link to ${r.competitors.join(', ')} but not to you`, sub: r.note, flush: true, body: r.opportunities.length ? dataTable([
      { key: 'domain', label: 'Domain', render: (o) => h('span', { class: 'cell-main' }, o.domain) },
      { key: 'rank', label: 'Rank', align: 'right', defaultDir: 'desc' },
      { key: 'links_to', label: 'Links to', render: (o) => (o.links_to || []).join(', ') },
    ], r.opportunities, { initialSort: { key: 'rank', dir: 'desc' }, label: 'Gap' }) : empty({ title: 'No gap found', compact: true }) }));
  }));
  append(p, card({ body: h('div', { class: 'stack-sm' }, h('div', { class: 'row' }, comps, goBtn), h('div', { class: 'small muted' }, 'Up to five competitors. Paid DataForSEO call.')) }), out);
}

function linkMonitor(siteId, p) {
  const urls = textarea({ rows: 4, placeholder: 'One URL per line: pages that link to you (guest posts, partners, directories…)', 'aria-label': 'Linking pages' });
  const add = btn('Add', { size: 'sm', iconName: 'plus' });
  const check = btn('Check all now', { kind: 'primary', size: 'sm', iconName: 'refresh' });
  const listEl = h('div');
  add.addEventListener('click', () => runBusy(add, async () => { const r = await POST('/link-monitor', { site_id: siteId, urls: urls.value.split(/\s+/).filter((x) => x.startsWith('http')) }); urls.value = ''; toast(`Added ${r.added}`, { type: 'success' }); load(); }));
  check.addEventListener('click', () => runBusy(check, async () => { const r = await POST('/link-monitor/check', { site_id: siteId }); toast(`${r.live} live · ${r.missing} missing · ${r.errors} errors`, { type: r.missing || r.errors ? 'error' : 'success' }); load(); }));
  append(p, card({ title: 'Watch known links', sub: 'HEO fetches each page and checks it still links to this site, with the anchor and rel (follow, nofollow, sponsored, ugc).', body: h('div', { class: 'stack-sm' }, urls, h('div', { class: 'row' }, add, check)) }), h('div', { class: 'mt-16' }, card({ flush: true, body: listEl })));
  const load = () => asyncSection(listEl, () => GET(`/link-monitor${qs({ site_id: siteId })}`), (rows) => rows.length ? dataTable([
    { key: 'source_url', label: 'Linking page', render: (r) => h('a', { href: r.source_url, target: '_blank', rel: 'noopener noreferrer', class: 'small' }, r.source_url) },
    { key: 'status', label: 'Status', render: (r) => (!r.status ? h('span', { class: 'faint' }, 'not checked') : r.status === 'live' ? badge('live', 'ok') : r.status === 'missing' ? badge('missing', 'bad') : badge(r.status.slice(0, 40), 'warn')) },
    { key: 'rel', label: 'Rel' }, { key: 'anchor', label: 'Anchor' },
    { key: 'last_checked', label: 'Checked', render: (r) => (r.last_checked ? fmt.time(r.last_checked) : '') },
    { key: 'x', label: '', sortable: false, render: (r) => btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', ariaLabel: 'Stop watching', onClick: async () => { await DEL(`/link-monitor/${r.id}`); load(); } }) },
  ], rows, { filterPlaceholder: 'Filter…', label: 'Monitored links' }) : empty({ title: 'No links watched yet', compact: true }));
  load();
}

/* Publishing (WordPress / Shopify) ---------------------------------------- */

async function pagePublishing(ctx) {
  append(ctx.root, pageHead('Publishing', 'Change titles, content and SEO fields on WordPress or Shopify safely: propose a change, review the before/after, publish it yourself, and roll it back with one click. Nothing reaches your site until you press Publish.'));
  const area = h('div');
  ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); publishingPanel(siteId, body, ctx); });
}

async function publishingPanel(siteId, el, ctx) {
  mount(el, loading(2));
  let st;
  try { st = await GET(`/cms/${siteId}`); } catch (err) { mount(el, errorBox(err, () => publishingPanel(siteId, el, ctx))); return; }
  if (!st.connected) { mount(el, cmsConnectCard(siteId, () => publishingPanel(siteId, el, ctx))); return; }
  const test = btn('Test connection', { size: 'sm', iconName: 'check', onClick: async () => { const r = await POST(`/cms/${siteId}/test`, {}); toast(r.message, { type: r.ok ? 'success' : 'error', timeout: 6000 }); } });
  const disc = btn('Disconnect', { size: 'sm', kind: 'ghost', onClick: async () => { if (await confirmDialog('Remove the saved CMS credentials for this site? Change history is kept.', { confirm: 'Disconnect' })) { await DEL(`/cms/${siteId}`); publishingPanel(siteId, el, ctx); } } });
  const t = tabs([
    { id: 'changes', label: 'Changes', render: (p) => cmsChanges(siteId, p) },
    { id: 'items', label: st.kind === 'shopify' ? 'Products & pages' : st.kind === 'webflow' ? 'CMS items' : 'Posts & pages', render: (p) => cmsItems(siteId, st, p) },
    ...(st.kind === 'wordpress' || st.kind === 'ghost' ? [{ id: 'draft', label: 'New draft', render: (p) => cmsNewDraft(siteId, p, ctx.query.doc, st.kind) }] : []),
  ], ctx.query.doc && (st.kind === 'wordpress' || st.kind === 'ghost') ? 'draft' : 'changes', () => {}, { label: 'Publishing' });
  mount(el, card({ title: `${{ shopify: 'Shopify', ghost: 'Ghost', webflow: 'Webflow' }[st.kind] || 'WordPress'} · ${st.base_url}`, sub: st.user ? `Signed in as ${st.user}` : '', actions: h('div', { class: 'row' }, test, disc), body: null }), h('div', { class: 'mt-16' }, t.el || t));
}

function cmsConnectCard(siteId, done) {
  const kind = select([{ value: 'wordpress', label: 'WordPress' }, { value: 'shopify', label: 'Shopify' }, { value: 'ghost', label: 'Ghost' }, { value: 'webflow', label: 'Webflow' }], 'wordpress', { 'aria-label': 'Platform' });
  const base = input({ placeholder: 'https://blog.example.com', 'aria-label': 'Site address' });
  const user = input({ placeholder: 'WordPress username', 'aria-label': 'Username', autocomplete: 'off' });
  const secret = input({ type: 'password', placeholder: 'Application password', 'aria-label': 'Secret', autocomplete: 'new-password' });
  const help = h('div', { class: 'small muted' });
  const sync = () => {
    const k = kind.value; const wp = k === 'wordpress';
    user.parentElement.hidden = !wp;
    base.placeholder = { wordpress: 'https://blog.example.com', shopify: 'your-store.myshopify.com', ghost: 'https://your-ghost-site.example', webflow: 'Webflow site ID' }[k];
    secret.placeholder = { wordpress: 'Application password', shopify: 'Admin API access token', ghost: 'Admin API key (id:secret)', webflow: 'Site API token' }[k];
    help.textContent = {
      wordpress: 'In WordPress go to Users → Profile → Application Passwords, add one named “HEO” and paste it here. Use an Editor account, not an administrator, where you can.',
      shopify: 'In Shopify admin go to Settings → Apps → Develop apps, create an app with read/write products and content scopes, install it and paste the Admin API access token.',
      ghost: 'In Ghost Admin go to Settings → Integrations → Add custom integration named “HEO” and paste its Admin API key. HEO can edit titles, content, excerpts, meta title/description and slugs, and create draft posts.',
      webflow: 'In Webflow open Site settings → Apps & integrations → API access, generate a token with CMS read and write access, and paste it with the Site ID (Site settings → General). HEO edits text fields of CMS items; changes go live when you publish them here.',
    }[k];
  };
  const save = btn('Connect', { kind: 'primary', iconName: 'link' });
  save.addEventListener('click', () => runBusy(save, async () => {
    await POST('/cms/connect', { site_id: siteId, kind: kind.value, base_url: base.value.trim(), username: user.value.trim(), app_password: secret.value, access_token: secret.value });
    const r = await POST(`/cms/${siteId}/test`, {});
    toast(r.message, { type: r.ok ? 'success' : 'error', timeout: 7000 });
    done();
  }));
  setTimeout(sync); kind.addEventListener('change', sync);
  return card({ title: 'Connect your CMS', sub: 'Credentials are encrypted on this computer and never shown again.', body: h('div', { class: 'stack-sm' },
    h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(220px, 1fr))' } }, field('Platform', kind), field('Address', base), field('Username', user), field('Secret', secret)), help, h('div', null, save)) });
}

function diffView(lines) {
  return h('pre', { class: 'diff', tabindex: '0' }, (lines || []).map((l) => h('div', { class: l.tag === '+' ? 'add' : l.tag === '-' ? 'del' : '' }, `${l.tag} ${l.text}`)));
}

function cmsChanges(siteId, p) {
  const listEl = h('div'); const detail = h('div', { class: 'mt-16' });
  append(p, card({ flush: true, body: listEl }), detail);
  const statusBadge = (s) => badge(s.replace('_', ' '), s === 'published' ? 'ok' : s === 'failed' ? 'bad' : s === 'proposed' ? 'warn' : 'neutral');
  const open = async (id) => {
    const c = await GET(`/cms/changes/${id}`);
    const pub = c.status === 'proposed' || c.status === 'failed' ? btn('Publish to live site…', { kind: 'primary', size: 'sm', iconName: 'upload', onClick: async () => {
      if (!(await confirmDialog(`This writes the new ${c.field} to “${c.item_title}” on your live site. HEO checks the live value has not changed since you proposed this, and keeps the old value for rollback.`, { title: 'Publish this change?', confirm: 'Publish', danger: false }))) return;
      try { await POST(`/cms/changes/${id}/publish`, { confirm: true }); toast('Published', { type: 'success' }); } catch (err) { toast(err.message, { type: 'error', timeout: 8000 }); }
      load(); open(id);
    } }) : null;
    const rej = c.status === 'proposed' || c.status === 'failed' ? btn('Reject', { size: 'sm', onClick: async () => { await POST(`/cms/changes/${id}/reject`, {}); load(); open(id); } }) : null;
    const rb = c.status === 'published' ? btn('Roll back…', { size: 'sm', iconName: 'refresh', onClick: async () => {
      if (!(await confirmDialog(`Write the previous ${c.field} back to “${c.item_title}” on your live site?`, { title: 'Roll back?', confirm: 'Roll back' }))) return;
      try { await POST(`/cms/changes/${id}/rollback`, { confirm: true }); toast('Rolled back', { type: 'success' }); } catch (err) { toast(err.message, { type: 'error', timeout: 8000 }); }
      load(); open(id);
    } }) : null;
    mount(detail, card({ title: `Change #${c.id}: ${c.field} of “${c.item_title}”`, sub: `Proposed by ${c.proposed_by} · ${fmt.ago(c.created_at)}${c.published_at ? ` · published ${fmt.ago(c.published_at)}` : ''}`, actions: h('div', { class: 'row' }, statusBadge(c.status), rej, rb, pub),
      body: h('div', { class: 'stack-sm' }, c.note ? h('div', null, h('span', { class: 'small muted' }, 'Why: '), c.note) : null, c.error ? alertBox('error', 'Last attempt failed', c.error) : null,
        c.item_url ? h('a', { href: c.item_url, target: '_blank', rel: 'noopener noreferrer', class: 'small' }, c.item_url) : null, diffView(c.diff)) }));
  };
  const load = () => asyncSection(listEl, () => GET(`/cms/${siteId}/changes`), (rows) => rows.length ? dataTable([
    { key: 'id', label: '#', align: 'right' },
    { key: 'item_title', label: 'Item', render: (c) => h('a', { href: '#', class: 'cell-main', onclick: (e) => { e.preventDefault(); open(c.id); } }, c.item_title || '(new)') },
    { key: 'field', label: 'Field' },
    { key: 'proposed_by', label: 'By', render: (c) => badge(c.proposed_by, c.proposed_by === 'mcp' ? 'warn' : 'neutral') },
    { key: 'status', label: 'Status', render: (c) => statusBadge(c.status) },
    { key: 'created_at', label: 'Proposed', render: (c) => fmt.time(c.created_at) },
  ], rows, { filterPlaceholder: 'Filter changes…', initialSort: { key: 'id', dir: 'desc' }, label: 'Changes' }) : empty({ iconName: 'upload', title: 'No changes yet', text: 'Open Posts & pages (or Products & pages), pick an item and propose a change. AI agents can propose changes over MCP too; they wait here for you.', compact: true }));
  load();
}

function cmsItems(siteId, st, p) {
  const types = st.kind === 'shopify' ? [{ value: 'product', label: 'Products' }, { value: 'page', label: 'Pages' }] : st.kind === 'webflow' ? [{ value: '', label: 'Loading collections…' }] : [{ value: 'post', label: 'Posts' }, { value: 'page', label: 'Pages' }];
  const ty = select(types, types[0].value, { 'aria-label': 'Type', style: { width: 'auto' } });
  let typesFilled = st.kind !== 'webflow';
  const search = input({ placeholder: 'Search…', 'aria-label': 'Search' });
  const listEl = h('div'); const editor = h('div', { class: 'mt-16' });
  const load = () => asyncSection(listEl, async () => { const r = await GET(`/cms/${siteId}/items${qs({ type: ty.value || undefined, search: search.value.trim() || undefined })}`); if (!typesFilled && r.types) { mount(ty, r.types.map((x) => h('option', { value: x.value, selected: x.value === r.item_type }, x.label))); typesFilled = true; } return r; }, (r) => r.items.length ? dataTable([
    { key: 'title', label: 'Title', render: (i) => h('a', { href: '#', class: 'cell-main', onclick: (e) => { e.preventDefault(); edit(i.id); } }, i.title || '(untitled)') },
    { key: 'status', label: 'Status', render: (i) => badge(i.status, 'neutral') },
    { key: 'modified', label: 'Modified', render: (i) => fmt.time(i.modified) },
  ], r.items, { filter: false, label: 'Items' }) : empty({ title: 'Nothing found', compact: true }));
  const edit = async (id) => {
    mount(editor, loading(2));
    const it = await GET(`/cms/${siteId}/item${qs({ type: ty.value, id })}`);
    const fields = Object.keys(it.fields);
    const fsel = select(fields.map((f) => ({ value: f, label: f.replace('_', ' ') })), fields[0], { 'aria-label': 'Field', style: { width: 'auto' } });
    const val = textarea({ rows: 12, 'aria-label': 'New value' });
    const cur = h('pre', { class: 'diff', style: { maxHeight: '220px' } });
    const note = input({ placeholder: 'Why this change (optional)', 'aria-label': 'Note' });
    const sync = () => { const v = it.fields[fsel.value] ?? ''; cur.textContent = v || '(empty)'; val.value = v; };
    const propose = btn('Propose change', { kind: 'primary', iconName: 'edit' });
    propose.addEventListener('click', () => runBusy(propose, async () => {
      const c = await POST('/cms/changes', { site_id: siteId, item_type: ty.value, item_id: id, field: fsel.value, value: val.value, note: note.value.trim() || undefined });
      toast(`Change #${c.id} proposed. Review and publish it under Changes.`, { type: 'success', timeout: 6000 });
    }));
    fsel.addEventListener('change', sync); sync();
    mount(editor, card({ title: `Edit “${it.title}”`, sub: it.url, body: h('div', { class: 'stack-sm' }, field('Field', fsel), h('div', { class: 'small muted' }, 'Live value now'), cur, field('New value', val), note, h('div', { class: 'row' }, propose, h('span', { class: 'small muted' }, 'Proposing does not change your site.'))) }));
  };
  ty.addEventListener('change', load);
  search.addEventListener('keydown', (e) => { if (e.key === 'Enter') load(); });
  append(p, card({ body: h('div', { class: 'row' }, ty, search, btn('Search', { size: 'sm', onClick: load })) }), h('div', { class: 'mt-16' }, card({ flush: true, body: listEl })), editor);
  load();
}

function cmsNewDraft(siteId, p, docId, kind = 'wordpress') {
  const title = input({ placeholder: 'Post title', 'aria-label': 'Title' });
  const body = textarea({ rows: 16, placeholder: 'Markdown. HEO converts it to HTML when it creates the WordPress draft.', 'aria-label': 'Content' });
  if (docId) GET(`/content/docs/${docId}`).then((d) => { title.value = (d.title || '').replace(/^Draft: /, ''); body.value = d.body || ''; }).catch(() => {});
  const propose = btn('Propose new draft', { kind: 'primary', iconName: 'plus' });
  propose.addEventListener('click', () => runBusy(propose, async () => {
    if (!title.value.trim() || !body.value.trim()) { toast('Add a title and content', { type: 'error' }); return; }
    const c = await POST('/cms/changes', { site_id: siteId, field: 'new_draft', title: title.value.trim(), value: body.value });
    toast(`Change #${c.id} proposed. Publishing it creates an unpublished ${kind === 'ghost' ? 'Ghost' : 'WordPress'} draft.`, { type: 'success', timeout: 7000 });
  }));
  append(p, card({ title: `New ${kind === 'ghost' ? 'Ghost' : 'WordPress'} draft`, sub: `Publishing this change creates a draft post in ${kind === 'ghost' ? 'Ghost' : 'WordPress'}; it does not go live until you publish it there.`, body: h('div', { class: 'stack-sm' }, field('Title', title), body, h('div', null, propose)) }));
}

/* Agent Hub (stage 4) ------------------------------------------------------ */

async function pageAgent(ctx) {
  append(ctx.root, pageHead('Agent Hub', 'Connect your own AI agent (OpenCode, Claude Code, Claude Desktop, Cursor…) to HEO over MCP. HEO gives it playbooks, every tool, and a data-backed plan for each site. Your agent proposes; you approve anything that costs money, contacts people or changes a live site.'));
  const setupEl = h('div'); const pbEl = h('div', { class: 'mt-16' }); const planEl = h('div', { class: 'mt-16' });
  append(ctx.root, setupEl, pbEl, planEl);
  asyncSection(setupEl, () => GET('/agent/setup'), (v) => card({ title: 'Connect an agent', sub: 'Copy one of these into your agent’s settings', body: tabs([
    { id: 'opencode', label: 'OpenCode', render: (p) => append(p, codeBlock(JSON.stringify(v.opencode, null, 2), { label: 'opencode.json', filename: 'opencode.json' }), h('div', { class: 'small muted mt-8' }, 'Put AGENTS.md (below) next to it so the agent knows how to drive HEO.')) },
    { id: 'claude-code', label: 'Claude Code', render: (p) => append(p, codeBlock(v.claude_code, { label: 'Terminal' })) },
    { id: 'claude-desktop', label: 'Claude Desktop', render: (p) => append(p, codeBlock(JSON.stringify(v.claude_desktop, null, 2), { label: 'claude_desktop_config.json' })) },
    { id: 'http', label: 'HTTP', render: (p) => append(p, codeBlock(`${v.http.url}\n${v.http.header}`, { label: 'Streamable HTTP endpoint' })) },
    { id: 'agents', label: 'AGENTS.md', render: (p) => append(p, codeBlock(v.agents_md, { label: 'AGENTS.md', filename: 'AGENTS.md', wrap: true, maxHeight: '360px' })) },
  ], 'opencode', () => {}, { label: 'Agent setup' }) }));
  asyncSection(pbEl, () => GET('/agent/playbooks'), (list) => {
    const view = h('div', { class: 'mt-8' });
    const show = async (name) => { const r = await GET(`/agent/playbooks/${encodeURIComponent(name.replace('/', '~'))}`); mount(view, codeBlock(r.text, { label: name, filename: `${name.replace('/', '-')}.md`, wrap: true, maxHeight: '420px' })); };
    return card({ title: 'Playbooks', sub: 'System instructions your agent reads over MCP (prompts heo_* and resources heo://playbooks/*)', body: h('div', null,
      h('div', { class: 'chip-list' }, list.map((p) => h('button', { class: 'chip', type: 'button', title: p.description, onclick: () => show(p.name) }, p.title))), view) });
  });
  const area = h('div'); planEl.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); planPanel(siteId, body); });
}

function planPanel(siteId, el) {
  asyncSection(el, () => GET(`/agent/plan${qs({ site_id: siteId })}`), (p) => {
    const areaKind = (a) => ({ technical: 'neutral', content: 'ok', ai_search: 'warn', performance: 'neutral', authority: 'ok', data: 'neutral' }[a] || 'neutral');
    return h('div', { class: 'stack' },
      card({ title: 'Optimization plan', sub: `${p.actions.length} actions · about ${p.total_effort_hours_estimate} hours (HEO estimate)`, flush: true, body: p.actions.length ? dataTable([
        { key: 'priority', label: 'Priority', align: 'right', defaultDir: 'desc' },
        { key: 'area', label: 'Area', render: (a) => badge(a.area.replace('_', ' '), areaKind(a.area)) },
        { key: 'title', label: 'Action', render: (a) => h('div', null, h('div', { class: 'cell-main' }, a.title), h('div', { class: 'small muted' }, a.why)) },
        { key: 'tools', label: 'Tools', sortable: false, render: (a) => h('div', { class: 'chip-list' }, (a.tools || []).map((t) => h('code', { class: 'small' }, t))) },
        { key: 'effort_hours_estimate', label: 'Hours (est.)', align: 'right' },
      ], p.actions, { initialSort: { key: 'priority', dir: 'desc' }, filterPlaceholder: 'Filter actions…', label: 'Plan' }) : empty({ title: 'Nothing to plan yet', text: 'Crawl the site first.', compact: true }) }),
      h('div', { class: 'small muted' }, p.note));
  });
}

/* Clients --------------------------------------------------------------------- */

async function pageClients(ctx) {
  const add = btn('New client', { kind: 'primary', iconName: 'plus', onClick: () => clientDialog(() => load()) });
  append(ctx.root, pageHead('Clients', 'Run SEO client work: target keywords with baselines, effort and price estimates, change requests, opportunity scores and progress reports. Estimates and scores are labelled as such — no tool can promise a #1 ranking.', add));
  const listEl = h('div'); ctx.root.appendChild(listEl);
  const load = () => asyncSection(listEl, () => GET('/clients'), (rows) => rows.length ? card({ flush: true, body: dataTable([
    { key: 'name', label: 'Client', render: (c) => h('a', { href: `#/clients/${c.id}`, class: 'cell-main' }, c.name) },
    { key: 'site_url', label: 'Site', render: (c) => h('span', { class: 'small' }, c.site_url || '—') },
    { key: 'targets', label: 'Targets', align: 'right' },
    { key: 'open_requests', label: 'Open requests', align: 'right' },
    { key: 'hourly_rate', label: 'Rate', align: 'right', render: (c) => `${c.currency} ${c.hourly_rate}/h` },
    { key: 'status', label: 'Status', render: (c) => badge(c.status, c.status === 'active' ? 'ok' : 'neutral') },
  ], rows, { label: 'Clients' }) }) : card({ body: empty({ iconName: 'sites', title: 'No clients yet', text: 'Add a client with their website, then their target keywords.', action: add }) }));
  load();
}

function clientDialog(done) {
  const name = input({ placeholder: 'Client or company name' }); const url = input({ placeholder: 'https://client-site.example' });
  const rate = input({ type: 'number', value: 50, min: 0, step: 1 }); const cur = input({ value: 'USD', style: { width: '90px' } }); const contact = input({ placeholder: 'Contact (optional)' });
  const m = modal({ title: 'New client', body: h('div', { class: 'stack-sm' }, field('Name', name), field('Website', url), h('div', { class: 'grid g-2' }, field('Hourly rate', rate), field('Currency', cur)), field('Contact', contact)),
    actions: [btn('Cancel', { onClick: () => m.close() }), btn('Create', { kind: 'primary', onClick: async () => {
      if (!name.value.trim()) { toast('Enter a name', { type: 'error' }); return; }
      const c = await POST('/clients', { name: name.value.trim(), url: url.value.trim() || undefined, hourly_rate: Number(rate.value) || 50, currency: cur.value.trim() || 'USD', contact: contact.value.trim() });
      store.getSites && store.getSites(true); m.close(); go(`#/clients/${c.id}`); if (done) done();
    } })] });
}

async function pageClientDetail(ctx) {
  const id = Number(ctx.params.id);
  let c; try { c = await GET(`/clients/${id}`); } catch (err) { mount(ctx.root, errorBox(err)); return; }
  const report = btn('Download report', { iconName: 'download', size: 'sm', onClick: () => downloadFile(`/clients/${id}/report.html`, `${c.name}-seo-report.html`) });
  const del = btn('Delete', { size: 'sm', kind: 'ghost', iconName: 'trash', onClick: async () => { if (await confirmDialog(`Delete client “${c.name}” with its targets and change requests? The site and its data stay.`)) { await DEL(`/clients/${id}`); go('#/clients'); } } });
  append(ctx.root, pageHead(c.name, `${c.site_url || 'No site linked'} · ${c.currency} ${c.hourly_rate}/h`, h('div', { class: 'row' }, report, del)));
  const body = h('div'); ctx.root.appendChild(body);
  mount(body, tabs([
    { id: 'targets', label: 'Targets', count: c.targets.length, render: (p) => clientTargets(id, c, p) },
    { id: 'requests', label: 'Change requests', count: c.change_requests.filter((r) => r.status === 'open' || r.status === 'in_progress').length, render: (p) => clientRequests(id, c, p) },
    { id: 'estimate', label: 'Estimate', render: (p) => clientEstimate(id, c, p) },
    { id: 'progress', label: 'Progress', render: (p) => clientProgress(id, p) },
    { id: 'log', label: 'History', render: (p) => append(p, card({ body: c.log.length ? h('ul', { class: 'small' }, c.log.map((l) => h('li', null, `${fmt.ago(l.at)} · ${l.text}`))) : empty({ title: 'Nothing yet', compact: true }) })) },
  ], ctx.query.tab || 'targets', () => {}, { label: 'Client' }));
}

function clientTargets(id, c, p) {
  const kws = textarea({ rows: 3, placeholder: 'One keyword per line', 'aria-label': 'Keywords' });
  const pos = input({ type: 'number', value: 3, min: 1, max: 100, style: { width: '90px' }, 'aria-label': 'Target position' });
  const add = btn('Add targets', { kind: 'primary', size: 'sm', iconName: 'plus' });
  const out = h('div', { class: 'mt-16' });
  add.addEventListener('click', () => runBusy(add, async () => { await POST(`/clients/${id}/targets`, { keywords: kws.value.split('\n').map((x) => x.trim()).filter(Boolean), target_position: Number(pos.value) || 3 }); kws.value = ''; load(); }));
  append(p, card({ title: 'Target keywords', sub: 'They are also added to the site’s Keywords list. The current position becomes the baseline when rank data exists.', body: h('div', { class: 'stack-sm' }, kws, h('div', { class: 'row' }, h('span', { class: 'small muted' }, 'Target position'), pos, add)) }), out);
  const load = () => asyncSection(out, () => GET(`/clients/${id}/opportunities`), (o) => card({ title: 'Targets and opportunity', sub: o.label, flush: true, body: o.items.length ? dataTable([
    { key: 'keyword', label: 'Keyword', render: (t) => h('span', { class: 'cell-main' }, t.keyword) },
    { key: 'baseline_position', label: 'Start', align: 'right', render: (t) => t.baseline_position ?? h('span', { class: 'faint' }, '—') },
    { key: 'current_position', label: 'Now', align: 'right', render: (t) => (t.current_position == null ? h('span', { class: 'faint', title: 'Not in the top 100 or not checked yet' }, '—') : h('strong', null, String(t.current_position))) },
    { key: 'target_position', label: 'Target', align: 'right' },
    { key: 'volume', label: 'Volume', align: 'right', render: (t) => (t.volume == null ? h('span', { class: 'faint' }, '—') : NF.format(t.volume)) },
    { key: 'difficulty', label: 'Difficulty', align: 'right', render: (t) => (t.difficulty == null ? h('span', { class: 'faint' }, '—') : Math.round(t.difficulty)) },
    { key: 'opportunity_score', label: 'Opportunity', align: 'right', defaultDir: 'desc', render: (t) => h('span', { title: t.reasons.join('; ') }, badge(String(t.opportunity_score), t.opportunity_score >= 70 ? 'ok' : t.opportunity_score >= 45 ? 'warn' : 'neutral')) },
  ], o.items, { initialSort: { key: 'opportunity_score', dir: 'desc' }, label: 'Targets' }) : empty({ title: 'No targets yet', compact: true }) }));
  load();
}

function clientRequests(id, c, p) {
  const title = input({ placeholder: 'What needs doing', 'aria-label': 'Title' });
  const pr = select([{ value: 'high', label: 'High' }, { value: 'medium', label: 'Medium' }, { value: 'low', label: 'Low' }], 'medium', { 'aria-label': 'Priority', style: { width: 'auto' } });
  const hrs = input({ type: 'number', min: 0, step: 0.5, placeholder: 'Hours', style: { width: '100px' }, 'aria-label': 'Estimated hours' });
  const add = btn('Add', { size: 'sm', iconName: 'plus' });
  const fromPlan = btn('Create from plan', { size: 'sm', kind: 'primary', iconName: 'sparkle' });
  const listEl = h('div', { class: 'mt-16' });
  let rows = c.change_requests;
  add.addEventListener('click', () => runBusy(add, async () => { if (!title.value.trim()) return; await POST(`/clients/${id}/requests`, { title: title.value.trim(), priority: pr.value, estimate_hours: hrs.value ? Number(hrs.value) : undefined }); title.value = ''; reload(); }));
  fromPlan.addEventListener('click', () => runBusy(fromPlan, async () => { const r = await POST(`/clients/${id}/requests-from-plan`, { max: 10 }); toast(`Created ${r.created} change requests`, { type: 'success' }); reload(); }));
  const reload = async () => { rows = (await GET(`/clients/${id}`)).change_requests; render(); };
  const statusSel = (r) => { const s = select(['open', 'in_progress', 'done', 'cancelled'].map((x) => ({ value: x, label: x.replace('_', ' ') })), r.status, { 'aria-label': 'Status', style: { width: 'auto' } }); s.addEventListener('change', async () => { await PUT(`/requests/${r.id}`, { status: s.value }); toast('Updated', { type: 'success', timeout: 1500 }); }); return s; };
  const render = () => mount(listEl, card({ flush: true, body: rows.length ? dataTable([
    { key: 'id', label: '#', align: 'right' },
    { key: 'title', label: 'Request', render: (r) => h('div', null, h('div', { class: 'cell-main' }, r.title), r.description ? h('div', { class: 'small muted' }, r.description.slice(0, 160)) : null) },
    { key: 'priority', label: 'Priority', render: (r) => badge(r.priority, r.priority === 'high' ? 'bad' : r.priority === 'medium' ? 'warn' : 'neutral') },
    { key: 'estimate_hours', label: 'Est. h', align: 'right' },
    { key: 'status', label: 'Status', sortable: false, render: statusSel },
    { key: 'source', label: 'From', render: (r) => h('span', { class: 'small muted' }, r.source) },
  ], rows, { filterPlaceholder: 'Filter…', label: 'Change requests' }) : empty({ title: 'No change requests', text: 'Add one, or create them from the optimization plan.', compact: true }) }));
  append(p, card({ body: h('div', { class: 'row', style: { flexWrap: 'wrap' } }, title, pr, hrs, add, fromPlan) }), listEl);
  render();
}

function clientEstimate(id, c, p) {
  const rate = input({ type: 'number', value: c.hourly_rate, min: 0, style: { width: '110px' }, 'aria-label': 'Hourly rate' });
  const months = input({ type: 'number', value: 6, min: 1, max: 24, style: { width: '80px' }, 'aria-label': 'Months' });
  const mh = input({ type: 'number', value: 10, min: 0, style: { width: '80px' }, 'aria-label': 'Hours per month' });
  const goBtn = btn('Estimate', { kind: 'primary', size: 'sm', iconName: 'activity' });
  const out = h('div', { class: 'mt-16' });
  goBtn.addEventListener('click', () => runBusy(goBtn, async () => {
    const e = await POST(`/clients/${id}/estimate`, { hourly_rate: Number(rate.value), months: Number(months.value), monthly_hours: Number(mh.value) });
    const money = (x) => `${e.currency} ${NF.format(Math.round(x))}`;
    const text = [`Estimate for ${e.client}`, ...e.lines.map((l) => `- ${l.item}: ${l.hours} h`), `One-off: ${e.one_off.hours} h, ${money(e.one_off.price_low)} – ${money(e.one_off.price_high)}`, `Retainer: ${e.retainer.hours_per_month} h/month, ${money(e.retainer.price_per_month)}/month for ${e.retainer.months} months (${e.retainer.covers})`, '', ...e.assumptions].join('\n');
    mount(out, h('div', { class: 'stack' },
      h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(200px, 1fr))' } },
        kpiCard({ label: 'One-off work', value: `${e.one_off.hours} h`, iconName: 'activity' }),
        kpiCard({ label: 'One-off price', value: `${money(e.one_off.price_low)} – ${money(e.one_off.price_high)}`, iconName: 'zap' }),
        kpiCard({ label: 'Monthly retainer', value: money(e.retainer.price_per_month), iconName: 'refresh', foot: `${e.retainer.hours_per_month} h/month` })),
      alertBox('info', 'Estimate only', e.label),
      card({ title: 'Breakdown', flush: true, body: dataTable([{ key: 'item', label: 'Item' }, { key: 'hours', label: 'Hours', align: 'right' }], e.lines, { filter: false, label: 'Estimate lines' }) }),
      codeBlock(text, { label: 'Copy into your proposal', wrap: true })));
  }));
  append(p, card({ title: 'Price and effort estimator', sub: 'Built from this site’s findings, rankings, AI visibility and backlinks', body: h('div', { class: 'row', style: { flexWrap: 'wrap' } }, h('span', { class: 'small muted' }, 'Rate'), rate, h('span', { class: 'small muted' }, 'Months'), months, h('span', { class: 'small muted' }, 'Hours/month'), mh, goBtn) }), out);
}

function clientProgress(id, p) {
  asyncSection(p, () => GET(`/clients/${id}/progress`), (v) => h('div', { class: 'stack' },
    h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))' } },
      kpiCard({ label: 'Keywords improved', value: `${v.targets_improved} / ${v.targets_total}`, iconName: 'activity' }),
      kpiCard({ label: 'At target', value: `${v.targets_reached} / ${v.targets_total}`, iconName: 'zap' }),
      kpiCard({ label: 'Changes shipped', value: String(v.change_requests.done), iconName: 'check', foot: `${v.change_requests.hours_done} h` })),
    v.health_score_history.length ? card({ title: 'Health score', body: sparkline(v.health_score_history.map((x) => x.score), { label: 'Health score over time' }) || '' }) : null,
    v.ai_visibility_history.length ? card({ title: 'AI mention rate', body: sparkline(v.ai_visibility_history.map((x) => Math.round((x.mention_rate || 0) * 100)), { label: 'AI mention rate over time' }) || '' }) : null,
    h('div', { class: 'small muted' }, v.note)));
}

/* Alerts ----------------------------------------------------------------------- */

async function pageAlerts(ctx) {
  const readAll = btn('Mark all read', { size: 'sm', iconName: 'check', onClick: async () => { await POST('/alerts/read', {}); load(); } });
  append(ctx.root, pageHead('Alerts', 'Ranking drops and gains, health-score drops, new critical issues, lost backlinks, missing partner links and AI visibility changes. Add the “Check alerts” step to an automation to get them on a schedule.', readAll));
  const listEl = h('div'); ctx.root.appendChild(listEl);
  const load = () => asyncSection(listEl, () => GET('/alerts'), (rows) => card({ flush: true, body: rows.length ? dataTable([
    { key: 'created_at', label: 'When', render: (a) => fmt.time(a.created_at) },
    { key: 'site_name', label: 'Site' },
    { key: 'severity', label: 'Level', render: (a) => badge(a.severity, a.severity === 'high' ? 'bad' : a.severity === 'medium' ? 'warn' : 'ok') },
    { key: 'message', label: 'What happened', render: (a) => h('span', { class: a.read_at ? 'muted' : 'cell-main' }, a.message) },
  ], rows, { filterPlaceholder: 'Filter alerts…', label: 'Alerts' }) : empty({ iconName: 'alert', title: 'No alerts', text: 'HEO compares each new measurement with the previous one and records changes here.', compact: true }) }));
  load();
}

/* Plugins ----------------------------------------------------------------------- */

async function pagePlugins(ctx) {
  append(ctx.root, pageHead('Plugins', 'Extend HEO with plugins: agent instructions, playbooks, prompts and workflows that chain HEO tools. Drop a plugin.json or .zip here. Plugins install disabled, run no code inside HEO, and can never publish to your sites or delete data.'));
  const drop = h('div', { class: 'dropzone', tabindex: '0', role: 'button', 'aria-label': 'Drop or choose a plugin file' }, icon('upload', 28), h('div', { class: 'cell-main' }, 'Drop plugin.json or a .zip here'), h('div', { class: 'small muted' }, 'or click to choose a file'));
  const file = h('input', { type: 'file', accept: '.json,.zip', hidden: true });
  const listEl = h('div', { class: 'mt-16' });
  const install = async (f) => {
    if (!f) return;
    if (f.size > 5 * 1024 * 1024) { toast('Plugin files must be under 5 MB', { type: 'error' }); return; }
    try {
      let body;
      if (f.name.toLowerCase().endsWith('.zip')) { const buf = new Uint8Array(await f.arrayBuffer()); let bin = ''; for (let i = 0; i < buf.length; i += 0x8000) bin += String.fromCharCode.apply(null, buf.subarray(i, i + 0x8000)); body = { zip_base64: btoa(bin), source: f.name }; }
      else body = { manifest: await f.text(), source: f.name };
      const p = await POST('/plugins', body);
      toast(`${p.name} installed (disabled). Review it and enable it.`, { type: 'success', timeout: 6000 });
      (p.warnings || []).forEach((w) => toast(w, { type: 'info', timeout: 9000 }));
      load();
    } catch (err) { toast(err.message, { type: 'error', timeout: 8000 }); }
  };
  drop.addEventListener('click', () => file.click());
  drop.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); file.click(); } });
  file.addEventListener('change', () => install(file.files[0]));
  drop.addEventListener('dragover', (e) => { e.preventDefault(); drop.classList.add('over'); });
  drop.addEventListener('dragleave', () => drop.classList.remove('over'));
  drop.addEventListener('drop', (e) => { e.preventDefault(); drop.classList.remove('over'); install(e.dataTransfer.files[0]); });
  append(ctx.root, card({ body: h('div', null, drop, file) }), listEl);
  const load = () => asyncSection(listEl, () => GET('/plugins'), (list) => list.length ? h('div', { class: 'stack' }, list.map((pl) => pluginCard(pl, load))) : card({ body: empty({ iconName: 'layers', title: 'No plugins yet', text: 'Two examples ship in the examples/plugins folder of the source zip: Local SEO starter and New client onboarding.', compact: true }) }));
  load();
}

function pluginCard(pl, reload) {
  const toggle = switchEl(pl.enabled ? 'Enabled' : 'Disabled', pl.enabled);
  toggle.input.addEventListener('change', async () => { await POST(`/plugins/${pl.id}/enable`, { enabled: toggle.input.checked }); reload(); });
  const rm = btn('Remove', { size: 'xs', kind: 'ghost', iconName: 'trash', onClick: async () => { if (await confirmDialog(`Remove plugin “${pl.name}”?`)) { await DEL(`/plugins/${pl.id}`); reload(); } } });
  const runOut = h('div');
  const wfs = (pl.workflows || []).map((w) => {
    const inputs = Object.entries(w.inputs || {}).map(([k, d]) => [k, d, input({ placeholder: d.description || k, value: d.default ?? '', 'aria-label': k })]);
    const run = btn('Run', { size: 'xs', kind: 'primary', iconName: 'play', disabled: !pl.enabled });
    run.addEventListener('click', () => runBusy(run, async () => {
      const body = {}; inputs.forEach(([k, d, el]) => { if (el.value !== '') body[k] = d.type === 'integer' || d.type === 'number' ? Number(el.value) : el.value; });
      const r = await POST(`/plugins/${pl.id}/run/${w.id}`, body);
      mount(runOut, codeBlock(JSON.stringify(r.result, null, 2), { label: `${w.title} — result`, maxHeight: '360px' }));
    }));
    return h('div', { class: 'stack-sm', style: { padding: '10px 0', borderTop: '1px solid var(--border)' } },
      h('div', { class: 'row' }, h('strong', null, w.title), h('code', { class: 'small' }, `plugin__${pl.id}__${w.id}`)), h('div', { class: 'small muted' }, w.description),
      h('div', { class: 'row', style: { flexWrap: 'wrap' } }, inputs.map(([k, , el]) => h('label', { class: 'small' }, k, ' ', el)), run));
  });
  return card({ title: `${pl.name} ${pl.version}`, sub: `${pl.description}${pl.author ? ` · by ${pl.author}` : ''}`, actions: h('div', { class: 'row' }, ...(pl.permissions || []).map((p) => badge(p, p === 'write' ? 'warn' : 'neutral')), toggle, rm),
    body: h('div', null, pl.agent_instructions ? h('details', null, h('summary', { class: 'small muted' }, 'Agent instructions'), h('div', { class: 'small', style: { whiteSpace: 'pre-wrap' } }, pl.agent_instructions)) : null,
      (pl.playbooks || []).length ? h('div', { class: 'small muted' }, `Playbooks: ${pl.playbooks.map((p) => p.title).join(', ')}`) : null, ...wfs, runOut) });
}

/* Brand mentions (stage 5) ---------------------------------------------------- */

async function pageMentions(ctx) {
  append(ctx.root, pageHead('Brand Mentions', 'Pages on the web that name your brand, from Google results through DataForSEO or SerpApi. HEO checks which already link to you; the rest are the easiest links to earn with a friendly note.'));
  const area = h('div'); ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); mentionsPanel(siteId, body); });
}

function mentionsPanel(siteId, el) {
  const scan = btn('Scan now', { kind: 'primary', iconName: 'search' });
  const only = switchEl('Only unlinked', false);
  const out = h('div', { class: 'mt-16' });
  scan.addEventListener('click', () => runBusy(scan, async () => { const r = await POST('/mentions/scan', { site_id: siteId }); toast(`${r.results_seen} results, ${r.new_mentions} new, ${r.links_checked} pages checked`, { type: 'success', timeout: 6000 }); load(); }));
  only.input.addEventListener('change', () => load());
  append(el, card({ body: h('div', { class: 'row', style: { flexWrap: 'wrap' } }, scan, only, h('span', { class: 'small muted' }, 'Uses your DataForSEO or SerpApi quota. Searches the brand name and aliases set on the site, excluding your own domain.')) }), out);
  const load = () => asyncSection(out, () => GET(`/mentions${qs({ site_id: siteId, unlinked: only.input.checked ? 1 : undefined })}`), (v) => h('div', { class: 'stack' },
    h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(160px, 1fr))' } },
      kpiCard({ label: 'Mentions', value: NF.format(v.total), iconName: 'search' }), kpiCard({ label: 'Link to you', value: NF.format(v.linked), iconName: 'link' }), kpiCard({ label: 'Unlinked', value: NF.format(v.unlinked), iconName: 'zap', foot: 'Outreach opportunities' })),
    card({ flush: true, body: v.items.length ? dataTable([
      { key: 'title', label: 'Page', render: (m) => h('div', null, h('a', { href: m.url, target: '_blank', rel: 'noopener noreferrer', class: 'cell-main' }, m.title || m.url), h('div', { class: 'small muted' }, m.snippet || '')) },
      { key: 'domain', label: 'Domain' },
      { key: 'links_to_site', label: 'Links to you', render: (m) => (m.links_to_site == null ? h('span', { class: 'faint' }, 'not checked') : m.links_to_site ? badge('yes', 'ok') : badge('no', 'warn')) },
      { key: 'first_seen', label: 'First seen', render: (m) => fmt.time(m.first_seen) },
      { key: 'x', label: '', sortable: false, render: (m) => (m.links_to_site === false ? btn('Draft note', { size: 'xs', onClick: () => go(`#/content?site=${siteId}&tab=write`) }) : '') },
    ], v.items, { filterPlaceholder: 'Filter mentions…', label: 'Mentions' }) : empty({ iconName: 'search', title: 'No mentions stored yet', text: 'Connect DataForSEO or SerpApi under Integrations, set the brand name on the site, then scan.', compact: true }) }),
    h('div', { class: 'small muted' }, v.note)));
  load();
}

/* Report delivery -------------------------------------------------------------- */

async function pageDelivery(ctx) {
  append(ctx.root, pageHead('Report Delivery', 'Send alerts and site reports to your own inbox or team chat. Add the “Check alerts” and “Send the site report” steps to an automation to get them on a schedule.'));
  const listEl = h('div'); const formEl = h('div', { class: 'mt-16' }); const sendEl = h('div', { class: 'mt-16' });
  append(ctx.root, listEl, formEl, sendEl);
  const load = () => asyncSection(listEl, () => GET('/deliveries'), (rows) => card({ title: 'Destinations', flush: true, body: rows.length ? dataTable([
    { key: 'name', label: 'Name', render: (d) => h('span', { class: 'cell-main' }, d.name) },
    { key: 'kind', label: 'Type', render: (d) => badge(d.kind, 'neutral') },
    { key: 'target', label: 'Goes to', render: (d) => h('span', { class: 'small' }, d.target) },
    { key: 'events', label: 'Sends', render: (d) => (d.events || []).join(', ') },
    { key: 'last_status', label: 'Last result', render: (d) => (d.last_status ? (d.last_status === 'ok' ? badge('ok', 'ok') : h('span', { class: 'small text-bad' }, d.last_status)) : h('span', { class: 'faint' }, '—')) },
    { key: 'x', label: '', sortable: false, render: (d) => h('div', { class: 'row' },
      btn('Test', { size: 'xs', onClick: async () => { const r = await POST(`/deliveries/${d.id}/test`, {}); toast(r.message, { type: r.ok ? 'success' : 'error', timeout: 8000 }); load(); } }),
      btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', ariaLabel: 'Remove destination', onClick: async () => { if (await confirmDialog(`Remove “${d.name}”?`)) { await DEL(`/deliveries/${d.id}`); load(); } } })) },
  ], rows, { filter: false, label: 'Destinations' }) : empty({ iconName: 'mail', title: 'No destinations yet', text: 'Add a webhook (Slack, Discord, Teams) or an email address below.', compact: true }) }));
  // form
  const kind = select([{ value: 'webhook', label: 'Webhook (Slack, Discord, Teams, any URL)' }, { value: 'email', label: 'Email (your SMTP server)' }], 'webhook', { 'aria-label': 'Type' });
  const name = input({ placeholder: 'e.g. Team Slack' });
  const url = input({ type: 'password', placeholder: 'https://hooks.slack.com/services/…', autocomplete: 'off' });
  const format = select(['slack', 'discord', 'teams', 'generic'].map((x) => ({ value: x, label: x })), 'slack', { 'aria-label': 'Format' });
  const to = input({ placeholder: 'you@example.com' }); const host = input({ placeholder: 'smtp.example.com' }); const port = input({ type: 'number', value: 587 });
  const user = input({ placeholder: 'SMTP username', autocomplete: 'off' }); const pass = input({ type: 'password', placeholder: 'SMTP password or app password', autocomplete: 'new-password' }); const from = input({ placeholder: 'reports@example.com' });
  const tls = select([{ value: 'starttls', label: 'STARTTLS (587)' }, { value: 'tls', label: 'TLS (465)' }], 'starttls', { 'aria-label': 'Encryption' });
  const evAlerts = switchEl('Alerts', true); const evReports = switchEl('Reports', true);
  const hook = h('div', { class: 'grid g-2' }, field('Webhook URL', url, { hint: 'Kept encrypted; only the host is shown afterwards.' }), field('Format', format));
  const mail = h('div', { class: 'grid g-2', hidden: true }, field('Send to', to), field('From', from), field('SMTP server', host), field('Port', port), field('Username', user), field('Password', pass), field('Encryption', tls));
  kind.addEventListener('change', () => { hook.hidden = kind.value !== 'webhook'; mail.hidden = kind.value !== 'email'; });
  const save = btn('Add destination', { kind: 'primary', iconName: 'plus' });
  save.addEventListener('click', () => runBusy(save, async () => {
    const events = [evAlerts.input.checked ? 'alerts' : null, evReports.input.checked ? 'reports' : null].filter(Boolean);
    const b = kind.value === 'webhook' ? { kind: 'webhook', name: name.value.trim() || 'Webhook', url: url.value.trim(), format: format.value, events }
      : { kind: 'email', name: name.value.trim() || 'Email', to: to.value.trim(), from: from.value.trim(), smtp_host: host.value.trim(), smtp_port: Number(port.value) || 587, username: user.value.trim(), password: pass.value, tls: tls.value, events };
    await POST('/deliveries', b); url.value = ''; pass.value = ''; toast('Destination added. Press Test to check it.', { type: 'success' }); load();
  }));
  mount(formEl, card({ title: 'Add a destination', body: h('div', { class: 'stack-sm' }, h('div', { class: 'grid g-2' }, field('Type', kind), field('Name', name)), hook, mail, h('div', { class: 'row' }, evAlerts, evReports), h('div', null, save)) }));
  const area = h('div');
  mount(sendEl, card({ title: 'Send a report now', body: area }));
  withSitePicker(area, ctx, (siteId, body) => { mount(body, btn('Send site report', { iconName: 'mail', onClick: async () => { const r = await POST('/deliveries/send-report', { site_id: siteId }); toast(`Sent to ${r.sent} destination(s)${r.failed.length ? `; ${r.failed.length} failed` : ''}`, { type: r.failed.length ? 'error' : 'success', timeout: 7000 }); load(); } })); });
  load();
}

/* Local SEO -------------------------------------------------------------------- */

async function pageLocal(ctx) {
  append(ctx.root, pageHead('Local SEO', 'Enter each business location once. HEO writes its LocalBusiness schema, checks the location page (name, address, phone, tap-to-call, map, hours) and looks for phone numbers or business schema anywhere on the site that match no location.'));
  const area = h('div'); ctx.root.appendChild(area);
  await withSitePicker(area, ctx, (siteId, body) => { clear(body); localPanel(siteId, body); });
}

function hoursText(hs) { return (hs || []).map((x) => `${x.days} ${x.opens}-${x.closes}`).join(', '); }
function parseHours(s) {
  const out = [];
  for (const part of String(s || '').split(',').map((x) => x.trim()).filter(Boolean)) {
    const m = part.match(/^(\S+)\s+(\d{2}:\d{2})\s*-\s*(\d{2}:\d{2})$/);
    if (!m) throw new Error(`Opening hours “${part}” should look like “Mo-Fr 09:00-17:00”`);
    out.push({ days: m[1], opens: m[2], closes: m[3] });
  }
  return out;
}

function locationForm(siteId, loc, onSaved) {
  const v = loc || {};
  const f = {
    name: input({ value: v.name || '', placeholder: 'Business name as customers see it' }),
    business_type: input({ value: v.business_type || 'LocalBusiness', placeholder: 'LocalBusiness, Dentist, Plumber, Restaurant…', list: 'heoBizTypes' }),
    street: input({ value: v.street || '', placeholder: 'Street and number' }), city: input({ value: v.city || '' }), region: input({ value: v.region || '', placeholder: 'State or region' }),
    postal_code: input({ value: v.postal_code || '' }), country: input({ value: v.country || '', placeholder: 'Country code, e.g. US' }),
    phone: input({ value: v.phone || '', placeholder: '+1 555 010 0000' }), page_url: input({ value: v.page_url || '', placeholder: 'https://example.com/locations/downtown' }),
    hours: input({ value: hoursText(v.hours), placeholder: 'Mo-Fr 09:00-17:00, Sa 10:00-14:00' }), price_range: input({ value: v.price_range || '', placeholder: '$$' }),
    lat: input({ type: 'number', step: 'any', value: v.lat ?? '' }), lng: input({ type: 'number', step: 'any', value: v.lng ?? '' }),
  };
  const types = h('datalist', { id: 'heoBizTypes' }, ['LocalBusiness', 'Organization', 'Store', 'Restaurant', 'CafeOrCoffeeShop', 'Dentist', 'Physician', 'MedicalBusiness', 'LegalService', 'Attorney', 'AccountingService', 'AutoRepair', 'Plumber', 'Electrician', 'HVACBusiness', 'RoofingContractor', 'GeneralContractor', 'RealEstateAgent', 'BeautySalon', 'HairSalon', 'ExerciseGym', 'Hotel', 'VeterinaryCare', 'ProfessionalService'].map((t) => h('option', { value: t })));
  const save = btn(loc ? 'Save location' : 'Add location', { kind: 'primary', iconName: loc ? 'check' : 'plus' });
  save.addEventListener('click', () => runBusy(save, async () => {
    const b = { site_id: siteId };
    for (const k of ['name', 'business_type', 'street', 'city', 'region', 'postal_code', 'country', 'phone', 'page_url', 'price_range']) b[k] = f[k].value.trim();
    b.hours = parseHours(f.hours.value);
    if (f.lat.value !== '') b.lat = Number(f.lat.value); if (f.lng.value !== '') b.lng = Number(f.lng.value);
    if (loc) await PUT(`/locations/${loc.id}`, b); else await POST('/locations', b);
    toast(loc ? 'Location saved' : 'Location added', { type: 'success' }); onSaved();
  }));
  return h('div', { class: 'stack-sm' }, types,
    h('div', { class: 'grid g-2' }, field('Name', f.name, { required: true }), field('Business type (schema.org)', f.business_type)),
    h('div', { class: 'grid g-2' }, field('Street', f.street), field('City', f.city), field('Region', f.region), field('Postal code', f.postal_code), field('Country', f.country), field('Phone', f.phone)),
    h('div', { class: 'grid g-2' }, field('Location page', f.page_url, { hint: 'The page about this location on your site' }), field('Opening hours', f.hours, { hint: 'Days, then opening and closing time; separate rows with commas' })),
    h('div', { class: 'grid g-2' }, field('Latitude (optional)', f.lat), field('Longitude (optional)', f.lng), field('Price range (optional)', f.price_range)),
    h('div', null, save));
}

function localPanel(siteId, el) {
  const listEl = h('div'); const auditEl = h('div', { class: 'mt-16' });
  append(el, listEl, auditEl);
  const openForm = (loc) => { const m = modal({ title: loc ? `Edit ${loc.name}` : 'Add a location', wide: true, body: locationForm(siteId, loc, () => { m.close(); load(); }) }); };
  const showSchema = async (loc) => {
    const r = await GET(`/locations/${loc.id}/schema`);
    modal({ title: `LocalBusiness schema · ${loc.name}`, wide: true, body: h('div', { class: 'stack-sm' },
      r.missing_recommended.length ? alertBox('warn', 'Some recommended details are missing', `Add ${r.missing_recommended.join(', ')} to this location for a complete listing.`) : null,
      codeBlock(r.html, { label: 'Paste into the page head', filename: 'local-business.html' }), h('div', { class: 'small muted' }, r.note)) });
  };
  const load = () => asyncSection(listEl, () => GET(`/sites/${siteId}/locations`), (rows) => card({ title: 'Locations', sub: 'Name, address and phone (NAP) exactly as you want them shown everywhere', flush: !!rows.length,
    actions: [btn('Add location', { kind: 'primary', size: 'sm', iconName: 'plus', onClick: () => openForm(null) })],
    body: rows.length ? dataTable([
      { key: 'name', label: 'Location', render: (l) => h('div', null, h('span', { class: 'cell-main' }, l.name), h('div', { class: 'small muted' }, l.business_type)) },
      { key: 'city', label: 'Address', render: (l) => h('span', { class: 'small' }, [l.street, l.city, l.region, l.postal_code, l.country].filter(Boolean).join(', ') || '—') },
      { key: 'phone', label: 'Phone', render: (l) => l.phone || h('span', { class: 'faint' }, '—') },
      { key: 'page_url', label: 'Page', render: (l) => (l.page_url ? h('a', { href: l.page_url, target: '_blank', rel: 'noopener noreferrer', class: 'small' }, l.page_url.replace(/^https?:\/\//, '')) : h('span', { class: 'faint' }, 'none')) },
      { key: 'hours', label: 'Hours', render: (l) => h('span', { class: 'small' }, hoursText(l.hours) || '—') },
      { key: 'x', label: '', sortable: false, render: (l) => h('div', { class: 'row' },
        btn('Schema', { size: 'xs', iconName: 'schema', onClick: () => showSchema(l) }), btn('Edit', { size: 'xs', onClick: () => openForm(l) }),
        btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', ariaLabel: 'Remove location', onClick: async () => { if (await confirmDialog(`Remove “${l.name}”?`)) { await DEL(`/locations/${l.id}`); load(); } } })) },
    ], rows, { filter: rows.length > 8, label: 'Locations' }) : empty({ iconName: 'sites', title: 'No locations yet', text: 'Add the address and phone of each place customers visit or call.', action: btn('Add location', { kind: 'primary', iconName: 'plus', onClick: () => openForm(null) }), compact: true }) }));
  const run = btn('Run local audit', { kind: 'primary', iconName: 'search' });
  const maxPages = input({ type: 'number', value: 30, min: 1, max: 60, style: { width: '90px' }, 'aria-label': 'Pages to scan' });
  const out = h('div', { class: 'mt-16' });
  run.addEventListener('click', () => runBusy(run, async () => { mount(out, loading(4)); try { renderAudit(await POST(`/sites/${siteId}/local-audit`, { max_pages: Number(maxPages.value) || 30 })); } catch (e) { mount(out, alertBox('error', 'Could not run the audit', e.message)); } }));
  const renderAudit = (r) => {
    const mark = (ok) => (ok === true ? badge('pass', 'ok') : ok === false ? badge('fix', 'bad') : badge('n/a', 'neutral'));
    mount(out, h('div', { class: 'stack' },
      h('div', { class: 'grid', style: { gridTemplateColumns: 'repeat(auto-fill, minmax(170px, 1fr))' } },
        kpiCard({ label: 'Local SEO score', value: `${r.score}`, iconName: 'activity', foot: `${r.checks_passed} of ${r.checks_total} checks` }),
        kpiCard({ label: 'Pages scanned', value: NF.format(r.pages_scanned), iconName: 'pages' }),
        kpiCard({ label: 'NAP consistency', value: r.nap.consistent ? 'Consistent' : 'Problems', iconName: r.nap.consistent ? 'check' : 'alert' })),
      ...r.locations.map((l) => card({ title: l.location.name, sub: l.page || 'No location page', flush: true, body: dataTable([
        { key: 'ok', label: 'Result', render: (c) => mark(c.ok) }, { key: 'label', label: 'Check', render: (c) => h('span', { class: 'cell-main' }, c.label) }, { key: 'detail', label: 'Found', render: (c) => h('span', { class: 'small muted' }, c.detail) },
      ], l.checks, { filter: false, label: 'Checks' }) })),
      card({ title: 'Name, address and phone across the site', body: r.nap.consistent ? h('p', { class: 'small' }, 'Every phone number and business schema HEO found matches one of your locations.') : h('div', { class: 'stack-sm' },
        ...r.nap.unknown_phones.map((p) => alertBox('warn', `A phone number ending ${p.phone_digits.slice(-4)} matches no location`, `Seen on ${p.page_count} page(s): ${p.pages.join(', ')}. If it's an old number, update those pages.`)),
        ...r.nap.schema_conflicts.map((c) => alertBox('warn', `Business schema with phone ${c.telephone} matches no location`, `On ${c.url}${c.address ? ` (address in schema: ${c.address})` : ''}.`))) }),
      h('div', { class: 'small muted' }, `${r.score_note} ${r.not_covered}`)));
  };
  append(auditEl, card({ title: 'Local audit', body: h('div', { class: 'stack-sm' }, h('div', { class: 'row', style: { flexWrap: 'wrap' } }, run, h('label', { class: 'small muted row' }, 'Crawled pages to check', maxPages)),
    h('div', { class: 'small muted' }, 'Fetches each location page, your home page and pages from the latest crawl (contact and location pages first). Respects your site; nothing is changed.'),
    h('div', { class: 'small muted' }, 'Replying to reviews? Content Studio → Write with AI → “Reply to a customer review” drafts a reply for you to edit; HEO never posts it.')) }), out);
  load();
}

/* Team ------------------------------------------------------------------------- */

async function pageTeam(ctx) {
  append(ctx.root, pageHead('Team', 'Give teammates their own sign-in when HEO runs as a server for your team. Admins can do everything; editors can crawl, write and propose changes but cannot publish, change settings or keys; viewers can only look.'));
  let me = { user: 'owner', role: 'admin' };
  try { me = await GET('/auth/me'); } catch { /* ignore */ }
  const signOut = me.user !== 'owner' ? btn('Sign out', { iconName: 'lock', onClick: async () => { try { await POST('/auth/logout', {}); } catch { /* ignore */ } try { sessionStorage.removeItem('heo-token'); } catch { /* ignore */ } location.reload(); } }) : null;
  if (me.role !== 'admin') { append(ctx.root, card({ body: empty({ iconName: 'lock', title: 'Only admins manage the team', text: `You are signed in as ${me.user} (${me.role}).`, action: signOut }) })); return; }
  if (signOut) append(ctx.root, h('div', { class: 'row mb-16' }, h('span', { class: 'small muted' }, `Signed in as ${me.user}`), signOut));
  const usersEl = h('div'); const addEl = h('div', { class: 'mt-16' }); const actEl = h('div', { class: 'mt-16' });
  append(ctx.root, card({ body: h('div', { class: 'small' }, 'To let teammates in, run ', h('code', null, 'heo serve --bind 0.0.0.0'), ' behind HTTPS (for example a reverse proxy) and add their accounts here. On this computer you are signed in as the owner through the desktop token.') }), h('div', { class: 'mt-16' }, usersEl), addEl, actEl);
  const loadUsers = () => asyncSection(usersEl, () => GET('/team/users'), (rows) => card({ title: 'Users', flush: !!rows.length, body: rows.length ? dataTable([
    { key: 'email', label: 'User', render: (u) => h('div', null, h('span', { class: 'cell-main' }, u.email), u.name ? h('div', { class: 'small muted' }, u.name) : null) },
    { key: 'role', label: 'Role', render: (u) => { const s = select(['admin', 'editor', 'viewer'].map((r) => ({ value: r, label: r })), u.role, { 'aria-label': `Role of ${u.email}`, style: { width: 'auto' } }); s.addEventListener('change', async () => { try { await PUT(`/team/users/${u.id}`, { role: s.value }); toast('Role changed', { type: 'success' }); } catch (e) { toast(e.message, { type: 'error' }); s.value = u.role; } }); return s; } },
    { key: 'last_login', label: 'Last sign-in', render: (u) => (u.last_login ? fmt.time(u.last_login) : h('span', { class: 'faint' }, 'never')) },
    { key: 'disabled', label: 'Status', render: (u) => (u.disabled ? badge('disabled', 'warn') : badge('active', 'ok')) },
    { key: 'x', label: '', sortable: false, render: (u) => h('div', { class: 'row' },
      btn(u.disabled ? 'Enable' : 'Disable', { size: 'xs', onClick: async () => { try { await PUT(`/team/users/${u.id}`, { disabled: !u.disabled }); loadUsers(); } catch (e) { toast(e.message, { type: 'error' }); } } }),
      btn('', { size: 'xs', kind: 'ghost', iconName: 'trash', ariaLabel: 'Remove user', onClick: async () => { if (await confirmDialog(`Remove ${u.email}? They are signed out at once.`)) { try { await DEL(`/team/users/${u.id}`); loadUsers(); } catch (e) { toast(e.message, { type: 'error' }); } } } })) },
  ], rows, { filter: rows.length > 8, label: 'Users' }) : empty({ iconName: 'users', title: 'No team accounts yet', text: 'Only you (the owner) can use HEO. Add a teammate below.', compact: true }) }));
  const email = input({ type: 'email', placeholder: 'teammate@example.com', autocomplete: 'off' }); const name = input({ placeholder: 'Name (optional)' });
  const role = select(['editor', 'viewer', 'admin'].map((r) => ({ value: r, label: r })), 'editor', { 'aria-label': 'Role' });
  const pw = input({ type: 'password', placeholder: 'At least 10 characters', autocomplete: 'new-password' });
  const add = btn('Add user', { kind: 'primary', iconName: 'plus' });
  add.addEventListener('click', () => runBusy(add, async () => { await POST('/team/users', { email: email.value.trim(), name: name.value.trim(), role: role.value, password: pw.value }); pw.value = ''; email.value = ''; name.value = ''; toast('User added. Share the password with them privately.', { type: 'success', timeout: 6000 }); loadUsers(); loadAct(); }));
  mount(addEl, card({ title: 'Add a user', body: h('div', { class: 'stack-sm' }, h('div', { class: 'grid g-2' }, field('Email', email), field('Name', name), field('Role', role), field('First password', pw, { hint: 'Stored only as a salted hash. They can change it after signing in.' })), h('div', null, add)) }));
  const loadAct = () => asyncSection(actEl, () => GET('/team/activity?limit=200'), (rows) => card({ title: 'Activity log', sub: 'Every change made through HEO’s server, and every sign-in', flush: !!rows.length, body: rows.length ? dataTable([
    { key: 'at', label: 'When', render: (a) => fmt.time(a.at) }, { key: 'actor', label: 'Who', render: (a) => h('span', { class: 'cell-main' }, a.actor) },
    { key: 'path', label: 'What', render: (a) => h('code', { class: 'small' }, `${a.method} ${a.path}`) },
    { key: 'status', label: 'Result', render: (a) => (a.status < 400 ? badge(String(a.status), 'ok') : badge(String(a.status), a.status === 403 || a.status === 401 ? 'warn' : 'bad')) },
  ], rows, { filterPlaceholder: 'Filter activity…', label: 'Activity' }) : empty({ iconName: 'activity', title: 'Nothing logged yet', compact: true }) }));
  loadUsers(); loadAct();
}

/* Sign-in for team servers ------------------------------------------------------ */

let loginOpen = false;
async function maybeShowLogin(fallbackMsg) {
  if (getToken() || loginOpen) return;
  let st = null; try { st = await (await fetch('/api/auth/status')).json(); } catch { /* ignore */ }
  if (!st || !st.team) { if (fallbackMsg) showTokenBanner(fallbackMsg); return; }
  loginOpen = true;
  const email = input({ type: 'email', placeholder: 'Email', autocomplete: 'username', 'aria-label': 'Email' });
  const pw = input({ type: 'password', placeholder: 'Password', autocomplete: 'current-password', 'aria-label': 'Password' });
  const err = h('div', { class: 'small text-bad' });
  const go = btn('Sign in', { kind: 'primary' });
  const submit = () => runBusy(go, async () => {
    err.textContent = '';
    const res = await fetch('/api/auth/login', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ email: email.value.trim(), password: pw.value }) });
    const j = await res.json().catch(() => ({}));
    if (!res.ok) { err.textContent = j.error || 'Could not sign in'; return; }
    try { sessionStorage.setItem('heo-token', j.token); } catch { /* ignore */ }
    m.close(); clear($('#banner')); store.sites = null; bus.connect(); router();
    toast(`Signed in as ${j.user.email} (${j.user.role})`, { type: 'success' });
  });
  pw.addEventListener('keydown', (e) => { if (e.key === 'Enter') submit(); });
  go.addEventListener('click', submit);
  const m = modal({ title: 'Sign in to HEO', onClose: () => { loginOpen = false; }, body: h('div', { class: 'stack-sm' }, email, pw, err, h('div', { class: 'small muted' }, 'Ask your HEO admin for an account.')), actions: [go] });
}

})();
