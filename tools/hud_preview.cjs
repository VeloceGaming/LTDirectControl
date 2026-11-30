// HUD preview (1.7.8): the mod's in-match screen as you would see it, drawn
// by the mod's real code without launching the game, with switches for the
// situation (pre-match, playing, cooling, dead, paused, AI ...), Tab and the
// selected target; and a gallery of every state on its own.
//
//   node tools/hud_preview.cjs [--bg=<screenshot.png>] [--no-test] [window ...]
//
// 1. Runs the window tests (`cargo test --release ui_identity` in probe/)
//    with LT_UI_EXPORT_DIR (records, templates, draw lists) and
//    LT_UI_PREVIEW (no comparison with the saved records).
// 2. Reads the game's pictures they name from the installed game
//    (`tools/hud_preview_assets.py`).
// 3. Renders each state below (`tools/hud_render.cjs`) over the screenshot
//    given with --bg (a 1920 x 1080 in-match screenshot, ideally without the
//    mod's HUD) or a plain striped backdrop.
// 4. Writes research/hud-preview/: index.html, one screen with switches
//    (each window a see-through layer, layers/<window>-<frame>.png), and
//    gallery.html with each state on its own (research/ is not in git).
// 5. Checks every text as the game's labels wrap it (tools/hud_render.cjs):
//    a one-line label that wraps, text taller than its box, text running
//    out of the coloured box around it. The gallery outlines each in red
//    and lists it; the list is also in issues.txt and on the console.
//
// A model of the game's renderer, not the game: layout, sizes, colours,
// glyphs and z order come out right; the game's own UI (its scoreboard, its
// score numbers), the battlefield, exact text rendering and team logos from
// a save do not (logos show as placeholders). The final check stays in game.
const fs = require('fs'), path = require('path'), { execFileSync } = require('child_process');
const MODULES = require('./node_module.cjs').dir + '/';
const EDGE = process.env.LT_EDGE || 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const { chromium } = require(MODULES + 'playwright');
const { replay, treePrims, drawPrims, PAGE, render, root } = require('./hud_render.cjs');

const OUT = path.join(root, 'research/hud-preview');
const EXPORT = path.join(OUT, 'export');
const args = process.argv.slice(2);
const bgArg = (args.find(a => a.startsWith('--bg=')) || '').slice(5);
const only = args.filter(a => !a.startsWith('--'));

// [window, frame, what it shows] — frames of the scripted tests in
// probe/src/ui_identity.rs.
const STATES = [
  ['hud', 8, 'Control started, no sample yet'],
  ['hud', 14, 'Alive, all skills ready'],
  ['hud', 60, 'Q and W cooling'],
  ['hud', 262, 'Cooling, a denied flash, R multi-use refill'],
  ['hud', 160, 'Q hovered: tooltip'],
  ['hud', 195, 'Next purchase hovered'],
  ['hud', 220, 'Shop button hovered'],
  ['hud', 230, 'Purchase, feedback banner'],
  ['hud', 250, 'Purchase made, level up'],
  ['hud', 290, 'R multi-use, W aiming'],
  ['hud', 315, 'Low health'],
  ['hud', 340, 'Dead: respawn count, veils, plate'],
  ['hud', 380, 'Respawned, recalling'],
  ['hud', 400, 'Another background colour'],
  ['hud', 430, 'Paused: plate'],
  ['hud', 450, 'AI control: plate'],
  ['hud', 472, 'Cooldown cheat on: the cheat tab'],
  ['column', 14, 'Purchase column: saving'],
  ['column', 29, 'Purchase column: ready (the gold covers two steps)'],
  ['column', 44, "Purchase column: the target's last step (next order)"],
  ['column', 59, 'Purchase column: recalling (the turret)'],
  ['column', 74, 'Purchase column: blocked (full inventory)'],
  ['column', 89, 'Purchase column: a one-step order'],
  ['column', 104, 'Purchase column: dead (the turret)'],
  ['session', 5, 'Spectating deck, loading'],
  ['session', 10, 'Character select, ready'],
  ['session', 14, 'Character select, a face hovered'],
  ['session', 17, 'Character select, Start hovered'],
  ['session', 20, 'Character select, Watch hovered (blink)'],
  ['session', 30, 'Button row, running'],
  ['session', 45, 'Button row, pause hovered: tooltip'],
  ['session', 49, 'Button row, pause pressed'],
  ['session', 66, 'Own-team vision hovered'],
  ['session', 110, 'Swap column open'],
  ['session', 120, 'Swap column folding'],
  ['session', 135, 'Paused'],
  ['session', 145, 'AI control: Take control'],
  ['session', 155, 'AI control, Take control hovered'],
  ['stats', 20, 'Stats wing and a champion target'],
  ['stats', 70, 'Stats wing only (target cleared)'],
  ['effect', 58, 'Low-health tint'],
  ['effect', 80, 'Death veil'],
  ['team', 7, 'Tab: one athlete dead'],
  ['team', 20, 'Tab held open'],
  ['team', 65, 'Tab again, values changed'],
  ['shop', 29, 'Shop: All items'],
  ['shop', 44, 'Shop: Upgrade paths'],
  ['shop', 46, 'Shop: sliding to Recommended (the column on its way out)'],
  ['shop', 59, 'Shop: Recommended'],
  ['shop', 74, 'Shop: My builds'],
  ['shop', 84, 'Shop: a filter hovered'],
  ['shop', 94, 'Shop: Pause while open hovered'],
  ['shop', 104, 'Shop: an item hovered'],
  ['shop', 114, "Shop: the band's Save hovered"],
  ['settings', 7, 'Settings: Combat'],
  ['settings', 15, 'Settings: Keybinds'],
  ['settings', 23, 'Settings: Camera'],
  ['settings', 31, 'Settings: Interface'],
  ['settings', 39, 'Settings: Sound'],
  ['settings', 47, 'Settings: Emotes'],
  ['settings', 55, 'Settings: Advanced, General'],
  ['settings', 63, 'Settings: Acquisition'],
  ['settings', 71, 'Settings: Debug'],
  ['settings', 79, 'Settings: Cheats'],
].filter(([w]) => !only.length || only.includes(w));


// The one-screen page: the layers stacked over the backdrop; the switches
// pick each layer's state (frames of the window tests).
const SCREEN = `<!doctype html><meta charset="utf-8"><title>HUD preview</title><style>
body{margin:0;background:#141311;color:#eeecec;font:14px system-ui,sans-serif}
.bar{display:flex;flex-wrap:wrap;gap:6px;align-items:center;padding:8px 12px;background:#1c1a18;position:sticky;top:0;z-index:2}
.bar b{margin:0 6px 0 12px;color:#cbc9c7;font-weight:600}.bar b:first-child{margin-left:0}
button{font:inherit;background:#2b2825;color:#cbc9c7;border:1px solid #4a4640;padding:4px 10px;cursor:pointer}
button.on{background:#eeecec;color:#0b0a09;border-color:#eeecec}button:disabled{opacity:.35;cursor:default}
.screen{position:relative;width:100%;max-width:1920px;aspect-ratio:16/9;margin:0 auto}
.screen img{position:absolute;inset:0;width:100%;height:100%;image-rendering:pixelated}
a{color:#fdee00}</style>
<div class=bar>
<b>Match</b><span id=phase></span>
<b>Playing</b><span id=detail></span>
<b>Show</b><span id=extra></span>
<b>Settings</b><span id=settings></span>
<a href="gallery.html" style="margin-left:auto">every state on its own</a></div>
<div class=screen><img src="layers/bg.png"><img id=effect><img id=score><img id=hud><img id=stats><img id=session><img id=team><img id=shop><img id=settings_layer></div>
<script>
const PHASES=[['loading','Loading'],['ready','Ready'],['playing','Playing'],['paused','Paused'],['ai','AI control']];
const DETAILS=[['ready',14,'Skills ready'],['cooling',60,'Cooling'],['tooltip',160,'Q tooltip'],['next',195,'Next item hovered'],['shop',220,'Shop hovered'],['bought',230,'Bought'],['levelup',250,'Level up'],['aiming',290,'Aiming'],['low',315,'Low health'],['dead',340,'Dead'],['recall',380,'Recalling']];
const EXTRAS=[['tab','Tab held'],['target','Target selected'],['swap','Swap column open'],['shop','Shop open']];
const SETTINGS=[['off',null,'Closed'],['combat',7,'Combat'],['keys',15,'Keybinds'],['camera',23,'Camera'],['interface',31,'Interface'],['sound',39,'Sound'],['emotes',47,'Emotes'],['general',55,'Advanced: General'],['acquisition',63,'Acquisition'],['debug',71,'Debug'],['cheats',79,'Cheats']];
const st={phase:'playing',detail:'ready',tab:false,target:true,swap:false,shop:false,settings:'off'};
function frames(){const f={},p=st.phase,d=DETAILS.find(x=>x[0]===st.detail);
 const control=p==='playing'||p==='paused';
 if(p==='loading')f.session=5;
 else if(p==='ready'){f.session=10;f.hud=5;}
 else if(p==='playing'){f.hud=d[1];f.session=st.swap?110:30;if(st.detail==='low')f.effect=58;if(st.detail==='dead')f.effect=80;}
 else if(p==='paused'){f.hud=430;f.session=135;}
 else if(p==='ai'){f.hud=450;f.session=145;}
 if(control){f.stats=st.target?20:70;f.score=60;if(st.shop)f.shop=29;}
 const sp=SETTINGS.find(x=>x[0]===st.settings);if(sp[1]!=null&&control)f.settings_layer=sp[1];
 if(st.tab&&p!=='loading'&&p!=='ready')f.team=st.detail==='dead'&&p==='playing'?7:20;
 return f;}
function draw(){const f=frames();for(const w of ['effect','score','hud','stats','session','team','shop','settings_layer']){const i=document.getElementById(w);const file=w==='settings_layer'?'settings':w;if(f[w]!=null){i.src='layers/'+file+'-'+f[w]+'.png';i.style.display='';}else i.style.display='none';}
 for(const b of document.querySelectorAll('[data-settings]'))b.classList.toggle('on',b.dataset.settings===st.settings);
 for(const b of document.querySelectorAll('[data-phase]'))b.classList.toggle('on',b.dataset.phase===st.phase);
 for(const b of document.querySelectorAll('[data-detail]')){b.classList.toggle('on',b.dataset.detail===st.detail);b.disabled=st.phase!=='playing';}
 for(const b of document.querySelectorAll('[data-extra]'))b.classList.toggle('on',st[b.dataset.extra]);}
const add=(id,list,attr,click)=>{const s=document.getElementById(id);for(const [k,,l] of list.map(x=>x.length===2?[x[0],0,x[1]]:x)){const b=document.createElement('button');b.textContent=l;b.dataset[attr]=k;b.onclick=()=>{click(k);draw();};s.append(b);}};
add('phase',PHASES,'phase',k=>st.phase=k);add('detail',DETAILS,'detail',k=>st.detail=k);add('extra',EXTRAS,'extra',k=>st[k]=!st[k]);add('settings',SETTINGS,'settings',k=>st.settings=k);
draw();
</script>`;

function run(cmd, cmdArgs, opts) {
  execFileSync(cmd, cmdArgs, { stdio: 'inherit', ...opts });
}

(async () => {
  fs.mkdirSync(EXPORT, { recursive: true });
  if (!args.includes('--no-test')) {
    console.log('Exporting the window tests ...');
    // One at a time: the shop scene sets shared state other tests reset.
    run('cargo', ['test', '--release', 'ui_identity', '--', '--quiet', '--include-ignored', '--test-threads=1'], {
      cwd: path.join(root, 'probe'),
      env: { ...process.env, LT_UI_EXPORT_DIR: EXPORT, LT_UI_PREVIEW: '1' },
    });
    console.log("Reading the game's pictures ...");
    run('python', [path.join(root, 'tools/hud_preview_assets.py'), EXPORT, path.join(OUT, 'assets.json')], { cwd: path.join(root, 'tools') });
  }
  const assets = fs.existsSync(path.join(OUT, 'assets.json'))
    ? JSON.parse(fs.readFileSync(path.join(OUT, 'assets.json'), 'utf8')) : {};
  const background = bgArg
    ? 'data:image/png;base64,' + fs.readFileSync(path.resolve(bgArg)).toString('base64') : null;
  const browser = await chromium.launch({ executablePath: EDGE, headless: true });
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 } });
  await page.setContent(PAGE);
  await page.addScriptTag({ content: 'window.renderInPage=' + require('./hud_render.cjs').renderInPage.toString() });
  const shots = [];
  for (const [win, frame, label] of STATES) {
    const dir = path.join(EXPORT, win);
    if (!fs.existsSync(path.join(dir, 'record.txt'))) { console.log('skipped (no export): ' + win); continue; }
    const prims = [];
    treePrims(replay(dir, frame), prims);
    drawPrims(dir, frame, prims);
    const png = await render(page, prims, assets, background, true);
    const file = `${win}-${frame}.png`;
    fs.writeFileSync(path.join(OUT, file), png);
    shots.push([win, frame, label, file, png.issues]);
  }
  // The one-screen view: each window's states as see-through layers.
  const LAYERS = { hud: [5, 14, 60, 160, 195, 220, 230, 250, 290, 315, 340, 380, 430, 450], session: [5, 10, 30, 110, 135, 145], stats: [20, 70], effect: [58, 80], team: [7, 20], score: [60], settings: [7, 15, 23, 31, 39, 47, 55, 63, 71, 79], shop: [29, 44, 59, 74] };
  fs.mkdirSync(path.join(OUT, 'layers'), { recursive: true });
  for (const [win, frames] of Object.entries(LAYERS)) {
    const dir = path.join(EXPORT, win);
    if (!fs.existsSync(path.join(dir, 'record.txt'))) continue;
    for (const frame of frames) {
      const prims = [];
      treePrims(replay(dir, frame), prims);
      drawPrims(dir, frame, prims);
      fs.writeFileSync(path.join(OUT, 'layers', `${win}-${frame}.png`), await render(page, prims, assets, 'none'));
    }
  }
  fs.writeFileSync(path.join(OUT, 'layers', 'bg.png'), await render(page, [], {}, background));
  await browser.close();
  const groups = { hud: 'In-match HUD and state plate', session: 'Button row, start panel, swap', stats: 'Stats panels', effect: 'Screen effects', team: 'Tab panel', shop: 'Shop window', settings: 'Settings window' };
  // The text checks, by state.
  const report = [];
  for (const [win, frame, label, , issues] of shots)
    for (const i of issues) report.push(`${win} ${frame} (${label}): ${i.path.replace(/^ingame\./, '')} "${i.text}": ${i.issues.join('; ')}`);
  fs.writeFileSync(path.join(OUT, 'issues.txt'), report.join('\n') + '\n');
  const esc = s => s.replace(/[&<>]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c]));
  let html = `<!doctype html><meta charset="utf-8"><title>HUD preview</title><style>
body{margin:0;background:#141311;color:#eeecec;font:15px system-ui,sans-serif}main{max-width:1800px;margin:0 auto;padding:16px}
h1{font-size:22px}h2{font-size:18px;margin:28px 0 8px}figure{margin:0 0 18px}figcaption{color:#cbc9c7;margin:4px 0}
img{width:100%;height:auto;display:block;border:1px solid #3a3938;image-rendering:pixelated}
ul.issues{color:#ff8a80;margin:4px 0 8px;padding-left:20px}</style><main>
<h1>HUD preview: every state</h1><p><a href="index.html" style="color:#fdee00">One screen with switches</a>. Drawn by the mod's own code in each state of its scripted test match (${new Date().toISOString().slice(0, 16).replace('T', ' ')} UTC). A model of the game's renderer: the final check stays in game.</p>`;
  for (const [win, title] of Object.entries(groups)) {
    const list = shots.filter(s => s[0] === win);
    if (!list.length) continue;
    html += `<h2>${title}</h2>`;
    for (const [, frame, label, file, issues] of list) {
      const notes = issues.length ? `<ul class=issues>${issues.map(i => `<li>${esc(i.path.split('.').slice(-2).join('.'))} "${esc(i.text)}": ${esc(i.issues.join('; '))}</li>`).join('')}</ul>` : '';
      html += `<figure><figcaption>${esc(label)} (frame ${frame})${issues.length ? ` · <b style="color:#ff8a80">${issues.length} text issue${issues.length > 1 ? 's' : ''}, outlined in red</b>` : ''}</figcaption>${notes}<img src="${file}" loading="lazy"></figure>`;
    }
  }
  fs.writeFileSync(path.join(OUT, 'gallery.html'), html + '</main>');
  fs.writeFileSync(path.join(OUT, 'index.html'), SCREEN);
  console.log(report.length ? `${report.length} text issues (outlined in red in gallery.html; issues.txt):\n  ` + report.join('\n  ') : 'No text issues.');
  console.log(`${shots.length} states; open ${path.relative(root, OUT)}${path.sep}index.html (one screen) or gallery.html`);
})().catch(e => { console.error(e); process.exit(1); });
