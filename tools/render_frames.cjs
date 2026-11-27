// Render frames of one exported window scene as see-through 1920 x 1080
// PNGs (1.7.9), with the HUD preview's renderer (`tools/hud_render.cjs`).
// Used by `tools/workshop_media.py`; run `node tools/hud_preview.cjs` first
// (it exports the scenes and reads the game's pictures).
//
//   node tools/render_frames.cjs <window> <first> <last> <step> <out folder>
//
// Writes <out>/<window>-<frame, 4 digits>.png.
const fs = require('fs'), path = require('path');
const MODULES = require('./node_module.cjs').dir + '/';
const EDGE = process.env.LT_EDGE || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const { chromium } = require(MODULES + 'playwright');
const { replay, treePrims, drawPrims, PAGE, render, renderInPage, root } = require('./hud_render.cjs');

const [win, first, last, step, out] = process.argv.slice(2);
if (!out) {
  console.error('usage: node tools/render_frames.cjs <window> <first> <last> <step> <out folder>');
  process.exit(2);
}
(async () => {
  const preview = path.join(root, 'research/hud-preview');
  const dir = path.join(preview, 'export', win);
  if (!fs.existsSync(path.join(dir, 'record.txt'))) {
    console.error(`no export for ${win}: run node tools/hud_preview.cjs first`);
    process.exit(1);
  }
  const assets = JSON.parse(fs.readFileSync(path.join(preview, 'assets.json'), 'utf8'));
  fs.mkdirSync(out, { recursive: true });
  const browser = await chromium.launch({ executablePath: EDGE, headless: true });
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
  await page.setContent(PAGE);
  await page.addScriptTag({ content: 'window.renderInPage=' + renderInPage.toString() });
  for (let f = +first; f <= +last; f += +step) {
    const prims = [];
    treePrims(replay(dir, f), prims);
    drawPrims(dir, f, prims);
    const file = path.join(out, `${win}-${String(f).padStart(4, '0')}.png`);
    fs.writeFileSync(file, await render(page, prims, assets, 'none'));
  }
  await browser.close();
})();
