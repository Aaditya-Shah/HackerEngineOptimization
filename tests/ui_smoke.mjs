// Opens every HEO screen in headless Chrome, fails on any script error or "Could not load" box, and saves
// screenshots. Usage: node tests/ui_smoke.mjs <heo-url> <chrome-executable> <screenshot-dir>
import { createRequire } from 'module';
const require = createRequire(import.meta.url);
const { chromium } = require(process.env.PLAYWRIGHT_PATH || '/opt/node-tools/node_modules/playwright');
const [url, exe, outDir] = process.argv.slice(2);
const routes = ['', 'sites', 'sites/1', 'crawls', 'crawls/1', 'analyze', 'aeo', 'geo', 'visibility', 'llms', 'performance', 'ranks', 'analytics', 'schema', 'keywords',
  'content', 'backlinks', 'publishing', 'agent', 'clients', 'clients/1', 'alerts', 'mentions', 'delivery', 'plugins', 'integrations', 'providers', 'mcp', 'automations', 'settings', 'compare', 'team', 'local'];
const browser = await chromium.launch({ executablePath: exe, args: ['--no-sandbox'] });
let failures = 0;
for (const theme of ['dark', 'light']) {
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, colorScheme: theme, deviceScaleFactor: 1 });
  const page = await ctx.newPage();
  const errors = [];
  page.on('pageerror', (e) => errors.push(`pageerror: ${e.message}`));
  page.on('console', (m) => { if (m.type() === 'error' && !/Failed to load resource/.test(m.text())) errors.push(`console: ${m.text()}`); });
  await page.goto(url, { waitUntil: 'networkidle' });
  for (const r of routes) {
    errors.length = 0;
    await page.evaluate((h) => { location.hash = `#/${h}`; }, r);
    await page.waitForTimeout(900);
    const nf = await page.$$eval('h1', (els) => els.some((e) => /Page not found/.test(e.innerText)));
    if (nf) errors.push('route shows Page not found');
    if (await page.evaluate(() => /\[object \w+\]|NaN|undefined%/.test(document.body.innerText))) errors.push('page shows [object …], NaN or undefined');
    const boxes = await page.$$eval('.alert.error, [role=alert]', (els) => els.map((e) => e.innerText.replace(/\s+/g, ' ').trim()).filter((t) => /not defined|is not a function|Cannot read|undefined|Could not load/.test(t)));
    const bad = [...errors, ...boxes];
    const name = r.replace(/\//g, '-') || 'overview';
    if (bad.length) { failures++; console.log(`✘ ${theme} #/${r}: ${bad.join(' | ')}`); } else if (theme === 'dark') console.log(`✔ #/${r}`);
    if (outDir) await page.screenshot({ path: `${outDir}/${theme}-${name}.png` });
  }
  // Interactions worth a screenshot: the local audit result and the live model picker.
  const extras = [
    ['local', 'Run local audit', 'local-audit', 6000],
    ['providers', 'Change', 'model-picker', 2500],
  ];
  for (const [r, label, name, wait] of extras) {
    errors.length = 0;
    await page.evaluate((h) => { location.hash = `#/${h}`; }, r);
    await page.waitForTimeout(1200);
    const b = page.getByRole('button', { name: label, exact: true }).first();
    if (!(await b.count())) { failures++; console.log(`✘ ${theme} #/${r}: no “${label}” button`); continue; }
    await b.click();
    await page.waitForTimeout(wait);
    const boxes = await page.$$eval('.alert.error', (els) => els.map((e) => e.innerText.replace(/\s+/g, ' ').trim()));
    const bad = [...errors, ...boxes];
    if (bad.length) { failures++; console.log(`✘ ${theme} ${name}: ${bad.join(' | ')}`); } else if (theme === 'dark') console.log(`✔ ${name}`);
    if (outDir) await page.screenshot({ path: `${outDir}/${theme}-${name}.png` });
    await page.keyboard.press('Escape');
  }
  await ctx.close();
}
await browser.close();
console.log(failures ? `${failures} screen(s) failed` : 'all screens OK');
process.exit(failures ? 1 : 0);
