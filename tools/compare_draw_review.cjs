// Offline pixel comparison of the drawn HUD (1.6.0-perf-dev3) against the
// dev2 UI-tree HUD. A layout test in a headless browser, not the game's
// renderer: both sides go through the same canvas code, so what it checks
// is that the draw lists put the same boxes, texts and glyphs in the same
// places, colours, sizes and z order as the dev2 nodes did.
//
//   node tools/compare_draw_review.cjs [--keep] [--base=dev3] [window ...]
//
// Inputs (made by `cargo test` in probe/ with LT_UI_EXPORT_DIR, see
// probe/src/ui_identity.rs):
//   probe/testdata/ui_pixels/dev2/<window>/  record.txt + <fnv>.ui (dev2,
//     the fixture: exported before any template changed)
//   research/ui-pixels/dev3/<window>/  record.txt + <fnv>.ui + draw_*.txt
//   --base=<set> compares against probe/testdata/ui_pixels/<set>/ instead of
//     dev2 (1.6.0-dev4): the dev3 set is the drawn HUD as 1.6.0-perf-dev3
//     exported it, draw lists included, so later builds compare against
//     what dev3 drew. A window the base set lacks is skipped (dev2 has no
//     Tab panel).
// For each review state (a window and a frame of its scripted test) both
// sides replay the write record up to that frame onto a model of the tree
// (templates, property writes, texts, visibility; node layout as in
// probe/src/fake_layout.rs), dev3 adds the frame's draw commands, and each
// is rendered flat on a 1920 x 1080 canvas sorted by (z, order). Prints the
// differing pixel count and the largest differing region per state.
// --keep writes the PNGs (<window>-<frame>-<base>.png, -now.png) and a diff
// image to research/ui-pixels/out/.
const fs=require('fs'),path=require('path');
// The author's Node modules and browser, as the other review tools use them;
// override with LT_NODE_MODULES (a folder ending in /) and LT_EDGE.
const MODULES=require('./node_module.cjs').dir+'/';
const EDGE=process.env.LT_EDGE||'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe';
const {chromium}=require(MODULES+'playwright');
const sharp=require(MODULES+'sharp');
const pixelmatchModule=require(MODULES+'pixelmatch');
const pixelmatch=pixelmatchModule.default||pixelmatchModule;
const root=path.resolve(__dirname,'..');
const BASE_SET=(process.argv.find(a=>a.startsWith('--base='))||'--base=dev2').slice(7);
const DEV2=path.join(root,'probe/testdata/ui_pixels',BASE_SET);
const DEV3=path.join(root,'research/ui-pixels/dev3');
const OUT=path.join(root,'research/ui-pixels/out');
const keep=process.argv.includes('--keep');
const only=process.argv.slice(2).filter(a=>!a.startsWith('--'));

// Review states: [window folder, frame, label].
const STATES=[
 ['hud',5,'HUD up, waiting for Start (not playing)'],
 ['hud',8,'control started, no sample yet'],
 ['hud',14,'alive, all skills ready'],
 ['hud',60,'Q and W cooling'],
 ['hud',262,'cooling with a denied flash, R multi-use refill'],
 ['hud',160,'Q hovered (tooltip open)'],
 ['hud',195,'next purchase tile hovered'],
 ['hud',220,'shop button hovered'],
 ['hud',230,'purchase, feedback banner'],
 ['hud',250,'purchase made, level up'],
 ['hud',290,'R multi-use, W aiming'],
 ['hud',315,'low health'],
 ['hud',340,'dead (respawn count, veils, plate)'],
 ['hud',380,'respawned, recalling'],
 ['hud',400,'new background colour'],
 ['hud',430,'paused (plate)'],
 ['hud',450,'AI control (plate)'],
 ['session',5,'session strip, Loading'],
 ['session',10,'session strip, Ready (chooser)'],
 ['session',20,'Ready, lane hovered'],
 ['session',30,'Running'],
 ['session',45,'Running, Pause hovered (tooltip)'],
 ['session',49,'Running, Pause pressed'],
 ['session',66,'own-team vision hovered'],
 ['session',110,'swap column open'],
 ['session',120,'swap column folding'],
 ['session',135,'Paused'],
 ['session',145,'AI control'],
 ['session',155,'AI control, Take control hovered'],
 ['stats',20,'stats panels, champion target'],
 ['stats',70,'own panel only (target cleared)'],
 ['effect',58,'low-health tint'],
 ['effect',80,'death veil'],
 // The Tab panel: a tree window in dev3, drawn since 1.6.1-dev1; only
 // --base=dev3 and later sets have it. Frame 7: one row dead (shade and
 // outlined countdown over the portrait).
 ['team',7,'Tab open, one row dead (countdown)'],
 ['team',20,'Tab held open'],
 ['team',65,'Tab open again, values changed'],
];

const {replay,treePrims,drawPrims,PAGE,renderInPage,images,render}=require('./hud_render.cjs');

async function raw(png){const {data,info}=await sharp(png).ensureAlpha().raw().toBuffer({resolveWithObject:true});return{data,info};}
// The largest 8-connected region of differing pixels: [pixels, x, y, w, h].
function largest(mask,w,h){const seen=new Uint8Array(w*h);let best=[0,0,0,0,0];const stack=[];for(let s=0;s<w*h;s++){if(!mask[s]||seen[s])continue;let n=0,x0=w,y0=h,x1=0,y1=0;stack.push(s);seen[s]=1;while(stack.length){const i=stack.pop();n++;const x=i%w,y=(i/w)|0;x0=Math.min(x0,x);y0=Math.min(y0,y);x1=Math.max(x1,x);y1=Math.max(y1,y);for(let dy=-1;dy<=1;dy++)for(let dx=-1;dx<=1;dx++){const X=x+dx,Y=y+dy;if(X<0||Y<0||X>=w||Y>=h)continue;const j=Y*w+X;if(mask[j]&&!seen[j]){seen[j]=1;stack.push(j);}}}if(n>best[0])best=[n,x0,y0,x1-x0+1,y1-y0+1];}return best;}

(async()=>{
 const browser=await chromium.launch({executablePath:EDGE,headless:true});
 if(keep)fs.mkdirSync(OUT,{recursive:true});
 let worst=0;const rows=[];
 try{
  const page=await browser.newPage({viewport:{width:1920,height:1080}});
  await page.setContent(PAGE);await page.addScriptTag({content:renderInPage.toString()});
  for(const [win,frame,label] of STATES.filter(s=>!only.length||only.includes(s[0]))){
   if(!fs.existsSync(path.join(DEV2,win))){rows.push(`${win.padEnd(7)} ${String(frame).padStart(3)}  ${label.padEnd(48)} skipped: no ${win} in the ${BASE_SET} set`);continue;}
   const t2=replay(path.join(DEV2,win),frame),t3=replay(path.join(DEV3,win),frame);
   const a=[];treePrims(t2,a);drawPrims(path.join(DEV2,win),frame,a);
   const b=[];treePrims(t3,b);
   const nodeCount=t=>[t.nodes.size,[...t.nodes.keys()].filter(k=>t.visible(k)).length];
   const [n2,v2]=nodeCount(t2),[n3,v3]=nodeCount(t3);const tree3=b.length;drawPrims(path.join(DEV3,win),frame,b);
   const [pa,pb]=[await render(page,a),await render(page,b)];
   const [ra,rb]=[await raw(pa),await raw(pb)];
   const diff=Buffer.alloc(ra.data.length);
   const count=pixelmatch(ra.data,rb.data,diff,1920,1080,{threshold:0.1,includeAA:false});
   const mask=new Uint8Array(1920*1080);for(let i=0;i<mask.length;i++)mask[i]=diff[i*4]===255&&diff[i*4+1]===0&&diff[i*4+2]===0?1:0;
   const [n,x,y,w,h]=largest(mask,1920,1080);
   worst=Math.max(worst,w,h);
   rows.push(`${win.padEnd(7)} ${String(frame).padStart(3)}  ${label.padEnd(48)} nodes ${String(n2).padStart(3)} (${String(v2).padStart(3)} shown) -> ${String(n3).padStart(3)} (${String(v3).padStart(3)} shown), ${String(b.length-tree3).padStart(3)} drawn  differing px ${String(count).padStart(5)}  largest region ${n} px ${w}x${h} at (${x},${y})`);
   if(keep){const name=`${win}-${frame}`;fs.writeFileSync(path.join(OUT,name+'-'+BASE_SET+'.png'),pa);fs.writeFileSync(path.join(OUT,name+'-now.png'),pb);await sharp(diff,{raw:{width:1920,height:1080,channels:4}}).png().toFile(path.join(OUT,name+'-diff.png'));}
  }
 }finally{await browser.close();}
 console.log(`window frame state                                           tree nodes ${BASE_SET} -> now, draw commands      pixel comparison`);
 for(const r of rows)console.log(r);
 console.log(`Largest differing region over all states: ${worst} px across.`);
})().catch(e=>{console.error(e);process.exitCode=1;});
