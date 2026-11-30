// The HUD renderer shared by the review and preview tools (1.7.8): replays
// a window's write record (templates, property writes, texts, visibility,
// the game's portrait and logo calls) onto a model of the UI tree, adds a
// frame's draw commands, and paints both flat on a 1920 x 1080 canvas in a
// headless browser, sorted by (z, order). A model of the game's renderer,
// not the game: layout, sizes, colours and z order come out right; the
// game's exact text rendering and its own UI do not.
const fs=require('fs'),path=require('path');
const root=path.resolve(__dirname,'..');
// ---- Templates and records ------------------------------------------------
function closing(s,open){let depth=0,quoted=false,escape=false;for(let i=open;i<s.length;i++){const c=s[i];if(quoted){if(escape)escape=false;else if(c==='\\')escape=true;else if(c==='"')quoted=false;continue;}if(c==='"')quoted=true;else if(c==='{')depth++;else if(c==='}'&&--depth===0)return i;}throw Error('unbalanced');}
function fields(src){const out={};let start=0,depth=0,quoted=false,escape=false;const part=t=>{const i=t.indexOf(':');if(i>0)out[t.slice(0,i).trim()]=t.slice(i+1).trim();};for(let i=0;i<src.length;i++){const c=src[i];if(quoted){if(escape)escape=false;else if(c==='\\')escape=true;else if(c==='"')quoted=false;continue;}if(c==='"')quoted=true;else if(c==='{')depth++;else if(c==='}'){if(--depth===0){part(src.slice(start,i+1));start=i+1;}}else if(c===';'&&depth===0){part(src.slice(start,i));start=i+1;}}part(src.slice(start));return out;}
// A node body: own field text and children [{id, type, body}].
function split(body){let own='',children=[],i=0,quoted=false;while(i<body.length){const c=body[i];if(quoted){own+=c;if(c==='"'&&body[i-1]!=='\\')quoted=false;i++;continue;}if(c==='"'){quoted=true;own+=c;i++;continue;}if(c==='#'){const m=/^#([A-Za-z0-9_]+):([A-Za-z0-9_]+)\s*\{/.exec(body.slice(i));if(m){const open=i+m[0].length-1,close=closing(body,open);children.push({id:m[1],type:m[2],body:body.slice(open+1,close)});i=close+1;continue;}}if(c==='{'){const close=closing(body,i);own+=body.slice(i,close+1);i=close+1;continue;}own+=c;i++;}return{own,children};}
class Tree{
 constructor(){this.nodes=new Map();this.seq=0;}
 // A root's visibility at spawn follows the fake tree's rule (fake_ui.rs:
 // `visible: false` before the first `#` of the first line), which the
 // record was made against: the game asked whether a root is shown, and the
 // record holds a visibility write only where the fake said no.
 spawn(parent,source){const m=/^\s*([A-Za-z0-9_]+):([A-Za-z0-9_]+)\s*\{/.exec(source);const open=source.indexOf('{'),close=closing(source,open);const p=parent+'.'+m[1];this.add(p,m[2],source.slice(open+1,close));const header=source.split('\n')[0].split('#')[0];this.nodes.get(p).props.visible=header.includes('visible: false')?'false':'true';}
 add(p,type,body){const {own,children}=split(body);const props=fields(own);this.nodes.set(p,{path:p,type,props,text:null,seq:this.seq++});for(const c of children)this.add(p+'.'+c.id,c.type,c.body);}
 // A block value (a button's `btn` or `text`) merges into the one it had:
 // a write of `text: { text: "F11"; }` keeps the template's font and size.
 set(p,src){const n=this.nodes.get(p);if(!n)return;for(const [k,v] of Object.entries(fields(src))){const old=n.props[k];if(v.startsWith('{')&&old&&old.startsWith('{')){const merged={...fields(old.slice(1,-1)),...fields(v.slice(1,-1))};n.props[k]='{'+Object.entries(merged).map(([a,b])=>a+': '+b).join('; ')+'}';}else n.props[k]=v;}}
 remove(p){for(const k of [...this.nodes.keys()])if(k===p||k.startsWith(p+'.'))this.nodes.delete(k);}
 visible(p){if(p==='ingame')return true;const n=this.nodes.get(p);if(!n)return true;if(n.props.visible==='false')return false;return this.visible(p.slice(0,p.lastIndexOf('.')));}
 len(v,parent){if(v==null)return 0;v=String(v).trim();if(v.endsWith('%'))return parent*parseFloat(v)/100;return parseFloat(v);}
 rect(p){if(p==='ingame'||!this.nodes.has(p))return[0,0,1920,1080];const n=this.nodes.get(p),pr=this.rect(p.slice(0,p.lastIndexOf('.'))),q=n.props;const w=this.len(q.width,pr[2]),h=this.len(q.height,pr[3]);const ax=parseFloat(q.anchor_x||0),ay=parseFloat(q.anchor_y||0),px=parseFloat(q.pivot_x||0),py=parseFloat(q.pivot_y||0);return[pr[0]+pr[2]*ax+this.len(q.x,pr[2])-w*px,pr[1]+pr[3]*ay+this.len(q.y,pr[3])-h*py,w,h];}
 z(p){const n=this.nodes.get(p);if(!n)return 0;if(n.props.z!=null)return parseInt(n.props.z);return this.z(p.slice(0,p.lastIndexOf('.')));}
}
// Replay a record (and its templates) up to and including `frame`.
function replay(dir,frame){
 const lines=fs.readFileSync(path.join(dir,'record.txt'),'utf8').replace(/\r\n/g,'\n').split('\n');
 const tree=new Tree();let index=-1,last=null;
 for(const line of lines){
  if(line.startsWith('## ')){index++;if(index>frame)break;last=null;continue;}
  if(index<0)continue;
  const k=line.slice(0,2);
  if(k==='S '){const m=/^S (\S+) len=\d+ fnv=([0-9a-f]+)$/.exec(line);const parent=m[1].slice(0,m[1].lastIndexOf('.'));tree.spawn(parent,fs.readFileSync(path.join(dir,m[2]+'.ui'),'utf8'));last=null;}
  else if(k==='P '){const i=line.indexOf(' | ');tree.set(line.slice(2,i),line.slice(i+3));last=null;}
  else if(k==='T '){const i=line.indexOf(' = ');const n=tree.nodes.get(line.slice(2,i));if(n){n.text=line.slice(i+3);last=n;}}
  else if(k==='V '){const [,p,v]=line.split(' ');const n=tree.nodes.get(p);if(n)n.props.visible=v;last=null;}
  else if(k==='X '){tree.remove(line.slice(2));last=null;}
  else if(k==='C '){const [,p,champion,size]=line.split(' ');const n=tree.nodes.get(p);if(n){n.props.champion=champion;n.props.fit=size;}last=null;}
  else if(k==='O '){const i=line.indexOf(' ',2);const n=tree.nodes.get(line.slice(2,i));if(n)n.props.logo=line.slice(i+1);last=null;}
  else if(k==='R '||line.startsWith('# ')){last=null;}
  else if(last){last.text+='\n'+line;}
 }
 if(index<frame)throw Error(dir+': no frame '+frame);
 return tree;
}
// `#~rrggbbaa` is a design grey the mod tones with the player's background
// (ui_theme.rs): at the default background it is the colour itself.
function color(v){if(!v)return null;const m=/#~?([0-9a-fA-F]{8})/.exec(v);return m?m[1].toLowerCase():null;}
function unquote(v){return v&&v.startsWith('"')?JSON.parse(v):v;}
const FONTS={'asset/lt_direct_control/font/numeric':'numeric','asset/lt_direct_control/font/medium':'medium'};
// The nearest visible coloured box around a node (a filled colour node or
// button), for the text checks: [x, y, w, h, path] or null.
function boxOf(tree,p){for(let a=p.slice(0,p.lastIndexOf('.'));a.includes('.');a=a.slice(0,a.lastIndexOf('.'))){const n=tree.nodes.get(a);if(!n)continue;let c=null;if(n.type==='color')c=color(n.props.color);else if(n.type==='color_icon_button')c=color(fields((n.props.btn||'{}').replace(/^\{|\}$/g,'')).back_color);if(c&&parseInt(c.slice(6),16)>0)return[...tree.rect(a),a];}return null;}
// The tree's visible nodes as flat primitives. Tree texts wrap and are
// checked as the game's labels (`wrap`); drawn texts do not wrap.
function treePrims(tree,prims){
 for(const n of [...tree.nodes.values()].sort((a,b)=>a.seq-b.seq)){
  if(!tree.visible(n.path))continue;
  const [x,y,w,h]=tree.rect(n.path),z=tree.z(n.path),q=n.props,order=n.seq;
  const rounding=/rounding:\s*(\d+)/.exec(q.rounding||'');const r=rounding?+rounding[1]:0;
  if(n.type==='color'){const c=color(q.color);if(c)prims.push({kind:'rect',x,y,w,h,z,r,c,order});}
  else if(n.type==='color_icon_button'){const b=fields((q.btn||'{}').replace(/^\{|\}$/g,''));const fill=color(b.back_color),edge=color(b.color),stroke=parseFloat(b.stroke||1);const rr=/rounding:\s*(\d+)/.exec(b.rounding||'');prims.push({kind:'button',x,y,w,h,z,r:rr?+rr[1]:2,fill,edge,stroke,order});
   // The button's own text (`text: { text; font; size; color; align }`).
   const t=fields((q.text||'{}').replace(/^\{|\}$/g,''));const label=unquote(t.text||'');if(label)prims.push({kind:'text',x,y,w,h,z,text:label,font:FONTS[unquote(t.font)]||'medium',size:parseFloat(t.size||16),c:color(t.color)||'ffffffff',ax:(t.align_x||'Center')[0],ay:(t.align_y||'Center')[0],outline:null,order:order+0.5,wrap:true,path:n.path,box:boxOf(tree,n.path+'.x')});}
  else if(n.type==='label'){const text=n.text!=null?n.text:(unquote(q.text)||'');if(!text)continue;const font=FONTS[unquote(q.font)]||'medium';prims.push({kind:'text',x,y,w,h,z,text,font,size:parseFloat(q.size||16),c:color(q.color)||'ffffffff',ax:(q.align_x||'Left')[0],ay:(q.align_y||'Top')[0],outline:q.outline==='1'?color(q.outline_color)||'000000ff':null,order,wrap:true,path:n.path,box:boxOf(tree,n.path)});}
  else if(n.type==='image'){const src=unquote(q.source||'');const tint=color(q.color)||'ffffffff';const mod=/^asset\/lt_direct_control\/ui\/(.+)$/.exec(src||'');const key=q.champion?'champion:'+q.champion:q.logo?'logo:'+q.logo:(src||'none')+'|'+unquote(q.rect_tag||'');prims.push({kind:'image',x,y,w,h,z,file:mod&&!q.rect_tag?mod[1]:null,key,champion:!!q.champion,tint,smooth:q.sample_linear!=='false',order});}
 }
}
// A frame's draw commands as primitives (after the tree at equal z).
function drawPrims(dir,frame,prims){
 for(const f of fs.readdirSync(dir).filter(f=>/^draw_.*\.txt$/.test(f)).sort()){
  // Frames in order; `= as before` repeats the previous frame's commands.
  const frames=[];
  for(const line of fs.readFileSync(path.join(dir,f),'utf8').replace(/\r\n/g,'\n').split('\n')){
   if(line.startsWith('## '))frames.push([]);
   else if(line==='= as before')frames[frames.length-1].push(...frames[frames.length-2]);
   else if(line&&frames.length)frames[frames.length-1].push(line);
  }
  let k=0;
  for(const line of frames[frame]||[]){
   const order=1e6+(k++);const t=line.split(' ');
   if(t[0]==='R'){const [x,y,w,h]=t[1].split(',').map(Number);prims.push({kind:'rect',x,y,w,h,z:+t[2],r:+t[3].slice(2),c:t[4].slice(1),order});}
   else if(t[0]==='T'){const m=/^T (\S+) (-?\d+) (\S+) (\S+) #([0-9a-f]{8}) ([LCR])([TCB]) (".*")$/.exec(line);const [x,y,w,h]=m[1].split(',').map(Number);prims.push({kind:'text',x,y,w,h,z:+m[2],font:m[3],size:+m[4],c:m[5],ax:m[6],ay:m[7],text:JSON.parse(m[8]),outline:null,order});}
   else if(t[0]==='I'){const [x,y]=t[1].split(',').map(Number);const file=t[4].replace(/^asset\/lt_direct_control\/ui\//,'');prims.push({kind:'sprite',x,y,z:+t[2],file,smooth:t[3]==='smooth',order});}
   else if(t[0]==='L'){const [x1,y1]=t[1].split(',').map(Number),[x2,y2]=t[2].split(',').map(Number);prims.push({kind:'line',x1,y1,x2,y2,z:+t[3],width:+t[4].slice(2),c:t[5].slice(1),order});}
   else if(t[0]==='G'){const [x,y,w,h]=t[1].split(',').map(Number);prims.push({kind:'svg',x,y,w,h,z:+t[2],c:t[3].slice(1),file:t[4].replace(/^asset\/lt_direct_control\/ui\//,''),order});}
   else throw Error('unknown draw line '+line);
  }
 }
}
function dataUrl(file,type){return 'data:'+type+';base64,'+fs.readFileSync(file).toString('base64');}

// ---- The page: one canvas, the same code for both sides --------------------
// Labels draw the game's rich text colour runs (<#rrggbbaa>, <> resets;
// 1.6.0-dev4, for the Tab panel's K/D/A); other tags are left out.
const PAGE=`<!doctype html><meta charset="utf-8"><style>
@font-face{font-family:numeric;src:url(${dataUrl(path.join(root,'probe/font/manrope_numeric.ttf'),'font/ttf')})}
@font-face{font-family:medium;src:url(${dataUrl(path.join(root,'probe/font/manrope_medium.ttf'),'font/ttf')})}
@font-face{font-family:pixel_s;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_s.ttf'),'font/ttf')})}
@font-face{font-family:pixel_m;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_m.ttf'),'font/ttf')})}
@font-face{font-family:pixel_b;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_b.ttf'),'font/ttf')})}
@font-face{font-family:pixel_l;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_l.ttf'),'font/ttf')})}
@font-face{font-family:pixel_m_thin;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_m_thin.ttf'),'font/ttf')})}
@font-face{font-family:pixel_b_thin;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_b_thin.ttf'),'font/ttf')})}
@font-face{font-family:pixel_badge;src:url(${dataUrl(path.join(root,'probe/font/lt_pixel_badge.ttf'),'font/ttf')})}
body{margin:0;background:#000}</style><canvas id=c width=1920 height=1080></canvas>`;
async function renderInPage(prims,images,assets,background,mark){
 const ctx=document.getElementById('c').getContext('2d');
 await document.fonts.load('20px numeric');await document.fonts.load('20px medium');for(const k of ['s','m','b','l','m_thin','b_thin','badge'])await document.fonts.load('16px pixel_'+k);
 const load=src=>new Promise(r=>{const i=new Image();i.onload=()=>r(i);i.src=src;});
 const imgs={};for(const [k,v] of Object.entries(images))imgs[k]=await load(v);
 const pics={};for(const [k,v] of Object.entries(assets||{}))pics[k]=await load(v);
 // A picture's opaque area (its figure inside the frame), measured once.
 const boxes=new Map();const opaque=pic=>{if(boxes.has(pic))return boxes.get(pic);const c=document.createElement('canvas');c.width=pic.width;c.height=pic.height;const g=c.getContext('2d');g.drawImage(pic,0,0);const d=g.getImageData(0,0,c.width,c.height).data;let top=c.height,left=c.width,right=0;for(let y=0;y<c.height;y++)for(let x=0;x<c.width;x++)if(d[(y*c.width+x)*4+3]>16){top=Math.min(top,y);left=Math.min(left,x);right=Math.max(right,x+1);}const b=top<c.height?{top,left,right}:{top:0,left:0,right:c.width};boxes.set(pic,b);return b;};
 const rgba=c=>'rgba('+parseInt(c.slice(0,2),16)+','+parseInt(c.slice(2,4),16)+','+parseInt(c.slice(4,6),16)+','+(parseInt(c.slice(6,8),16)/255)+')';
 // The battlefield: a fixed, textured backdrop so alpha shows.
 if(background==='none'){ctx.clearRect(0,0,1920,1080);}// A see-through layer (the preview's screen).
 else if(background){ctx.drawImage(await load(background),0,0,1920,1080);}
 else{ctx.fillStyle='#3c4a3a';ctx.fillRect(0,0,1920,1080);for(let i=0;i<1920;i+=40){ctx.fillStyle=i%80?'#46553f':'#33402f';ctx.fillRect(i,0,20,1080);}}
 const box=(x,y,w,h,r)=>{ctx.beginPath();if(r>0&&ctx.roundRect)ctx.roundRect(x,y,w,h,r);else ctx.rect(x,y,w,h);};
 const hash=s=>{let h=2166136261;for(const ch of s)h=Math.imul(h^ch.charCodeAt(0),16777619);return h>>>0;};
 // Text as the game's labels draw it (1.7.8 tools): colour runs
 // (<#rrggbbaa>, <> resets), inline icons as a box 1.2 x the size wide
 // (as hud_style::width), and, for tree labels, wrapping: a line breaks
 // at a word (CJK: any character) once it would come within WRAP_MARGIN
 // px of the box's right edge (the game broke "All items" in a 70 px box
 // and kept "Right-click any item to buy it. Purchases are final." on one
 // line, 339 px in a 356 px box), and a word wider than the box breaks
 // between letters (the game broke "Recommende / d"). Returns the checks:
 // a one-line label that wraps, lines taller than the box, ink outside
 // the coloured box around it.
 const WRAP_MARGIN=2;
 // The game's labels draw text at 16 px and below about 1 px a letter
 // wider than the font's own advances (measured on a 1.7.8-dev3 in-game
 // screenshot: 12-15 px text 1.12-1.24 x the font's width, 18 and 24 px
 // text 0.9-1.0 x; one extra px a letter fits all within about 10%).
 const SMALL=16,EXTRA=1;
 const text=(p,dx,dy,c)=>{
  ctx.font=p.size+'px '+(p.font.startsWith('pixel_')?p.font+', numeric':p.font);ctx.textBaseline={T:'top',C:'middle',B:'bottom'}[p.ay];
  const hard=[[]];let col=c;
  for(const part of p.text.split(/(<[^>]*>)/)){
   if(!part)continue;
   const m=/^<#([0-9a-fA-F]{8})>$/.exec(part);
   if(m){col=m[1].toLowerCase();continue;}
   if(part==='<>'){col=c;continue;}
   if(part.startsWith('<i#')){hard[hard.length-1].push({icon:true,w:p.size*1.2,col});continue;}
   if(part.startsWith('<')&&part.endsWith('>'))continue;
   for(const ch of part){if(ch==='\n'){hard.push([]);continue;}hard[hard.length-1].push({ch,col,w:ctx.measureText(ch).width+(p.wrap&&p.size<=SMALL?EXTRA:0)});}
  }
  const cjk=a=>a.ch&&a.ch.codePointAt(0)>=0x2e80;
  const max=p.w-WRAP_MARGIN,lines=[];
  // A word's width without its trailing space.
  const fit=w=>w.filter((a,i)=>!(a.ch===' '&&i===w.length-1)).reduce((s,a)=>s+a.w,0);
  for(const line of hard){
   if(!p.wrap||p.w<=0){lines.push(line);continue;}
   const words=[];let word=[];
   for(const a of line){if(a.icon||cjk(a)){if(word.length)words.push(word);words.push([a]);word=[];}else{word.push(a);if(a.ch===' '){words.push(word);word=[];}}}
   if(word.length)words.push(word);
   let cur=[],cw=0;
   for(const w of words){
    const ww=fit(w);
    if(cw>0&&cw+ww>max){lines.push(cur);cur=[];cw=0;}
    if(ww>max){for(const a of w){if(cw>0&&cw+a.w>max){lines.push(cur);cur=[];cw=0;}cur.push(a);cw+=a.w;}}
    else{for(const a of w){cur.push(a);cw+=a.w;}}
   }
   lines.push(cur);
  }
  const lh=p.size*1.2;
  let y=p.ay==='T'?p.y:p.ay==='C'?p.y+p.h/2-(lines.length-1)*lh/2:p.y+p.h-(lines.length-1)*lh;
  let left=Infinity,right=-Infinity;
  for(const line of lines){
   const used=line.slice();while(used.length&&used[used.length-1].ch===' ')used.pop();
   const total=used.reduce((s,a)=>s+a.w,0);
   let rx=(p.ax==='L'?p.x:p.ax==='C'?p.x+p.w/2-total/2:p.x+p.w-total)+dx;
   if(used.length){left=Math.min(left,rx);right=Math.max(right,rx+total);}
   ctx.textAlign='left';
   for(const a of used){
    if(a.icon){ctx.fillStyle='rgba(200,200,200,.35)';const s=p.size*0.9;ctx.fillRect(rx+(a.w-s)/2,y+dy-(p.ay==='T'?0:s/2),s,s);}
    else{ctx.fillStyle=rgba(a.col);ctx.fillText(a.ch,rx,y+dy);}
    rx+=a.w;
   }
   y+=lh;
  }
  const issues=[];
  if(!p.wrap)return issues;
  if(lines.length>hard.length&&p.ay!=='T')issues.push('wraps onto '+lines.length+' lines');
  if(lines.length*lh>p.h+2)issues.push(lines.length+' line'+(lines.length>1?'s':'')+' do not fit its '+Math.round(p.h)+' px height');
  if(p.box&&right>left&&(left<p.box[0]-1||right>p.box[0]+p.box[2]+1))issues.push('runs out of its box ('+p.box[4].split('.').pop()+')');
  // Tight: what is left of the measurement's error (about 10%, see
  // EXTRA): text with under SLACK of its width to spare is flagged too.
  const SLACK=0.06,widest=Math.max(0,...lines.map(l=>l.filter((a,i)=>!(a.ch===' '&&i===l.length-1)).reduce((s,a)=>s+a.w,0)));
  if(!issues.length&&p.ay!=='T'&&hard.length===1&&lines.length===1&&widest*(1+SLACK)>max)issues.push('close to wrapping');
  if(!issues.length&&p.box&&right>left&&right+(right-left)*SLACK>p.box[0]+p.box[2])issues.push('tight in its box ('+p.box[4].split('.').pop()+')');
  return issues;};
 const tinted=(img,w,h,tint,smooth)=>{const c=document.createElement('canvas');c.width=Math.max(1,Math.round(w));c.height=Math.max(1,Math.round(h));const g=c.getContext('2d');g.imageSmoothingEnabled=smooth;g.drawImage(img,0,0,c.width,c.height);const d=g.getImageData(0,0,c.width,c.height);const t=[0,2,4,6].map(i=>parseInt(tint.slice(i,i+2),16)/255);for(let i=0;i<d.data.length;i+=4)for(let k=0;k<4;k++)d.data[i+k]=Math.round(d.data[i+k]*t[k]);g.putImageData(d,0,0);return c;};
 prims.sort((a,b)=>a.z-b.z||a.order-b.order);
 const flagged=[];
 for(const p of prims){
  if(p.kind==='rect'){ctx.fillStyle=rgba(p.c);box(p.x,p.y,p.w,p.h,p.r);ctx.fill();}
  else if(p.kind==='button'){// The runner's look as the review renders it: a border `stroke` px wide inside the box, the fill within it (an opaque fill covers a whole-box border; a see-through one gets four border strips).
   const s=p.stroke,opaque=p.fill&&parseInt(p.fill.slice(6),16)===255;
   if(p.edge&&opaque){ctx.fillStyle=rgba(p.edge);box(p.x,p.y,p.w,p.h,p.r);ctx.fill();}
   else if(p.edge&&s>0){ctx.fillStyle=rgba(p.edge);for(const [x,y,w,h] of [[p.x,p.y,p.w,s],[p.x,p.y+p.h-s,p.w,s],[p.x,p.y+s,s,p.h-2*s],[p.x+p.w-s,p.y+s,s,p.h-2*s]])ctx.fillRect(x,y,w,h);}
   if(p.fill){ctx.fillStyle=rgba(p.fill);box(p.x+s,p.y+s,p.w-2*s,p.h-2*s,Math.max(0,p.r-s));ctx.fill();}}
  else if(p.kind==='text'){if(p.outline){ctx.save();ctx.font=p.size+'px '+(p.font.startsWith('pixel_')?p.font+', numeric':p.font);ctx.lineWidth=2;ctx.strokeStyle=rgba(p.outline);ctx.textAlign={L:'left',C:'center',R:'right'}[p.ax];ctx.textBaseline={T:'top',C:'middle',B:'bottom'}[p.ay];const x=p.ax==='L'?p.x:p.ax==='C'?p.x+p.w/2:p.x+p.w;const y=p.ay==='T'?p.y:p.ay==='C'?p.y+p.h/2:p.y+p.h;ctx.strokeText(p.text,x,y);ctx.restore();}const found=text(p,0,0,p.c);if(found.length)flagged.push([p,found]);}
  else if(p.kind==='image'&&!p.file&&pics[p.key]){const pic=pics[p.key];if(p.champion){// The game's face fit (its own face math, not known here): the idle
    // frame at sprite scale 2, the head at the box's top, centred on the
    // figure (an approximation; the whole frame centred showed the feet).
    const w=pic.width*2,h=pic.height*2,b=opaque(pic);const cx=(b.left+b.right)/2*2;
    ctx.save();ctx.beginPath();ctx.rect(p.x,p.y,p.w,p.h);ctx.clip();ctx.imageSmoothingEnabled=false;ctx.drawImage(pic,Math.round(p.x+p.w/2-cx),Math.round(p.y+2-b.top*2),w,h);ctx.restore();}
   else ctx.drawImage(tinted(pic,p.w,p.h,p.tint,p.smooth),p.x,p.y);}
  else if(p.kind==='line'){ctx.strokeStyle=rgba(p.c);ctx.lineWidth=p.width;ctx.beginPath();ctx.moveTo(p.x1,p.y1);ctx.lineTo(p.x2,p.y2);ctx.stroke();}
  else if(p.kind==='svg'){const i=imgs[p.file];if(i)ctx.drawImage(tinted(i,p.w,p.h,p.c,true),p.x,p.y);}
  else if(p.kind==='image'){if(p.file&&imgs[p.file])ctx.drawImage(tinted(imgs[p.file],p.w,p.h,p.tint,p.smooth),p.x,p.y);else{const h=hash(p.key);ctx.fillStyle='rgba('+(h&255)+','+(h>>8&255)+','+(h>>16&255)+','+(parseInt(p.tint.slice(6),16)/255)+')';ctx.fillRect(p.x,p.y,p.w,p.h);}}
  else if(p.kind==='sprite'){const i=imgs[p.file];ctx.imageSmoothingEnabled=p.smooth;ctx.drawImage(i,p.x,p.y);}
 }
 // Flagged texts: a red outline on top (`mark`), and the list.
 if(mark){ctx.strokeStyle='#ff2d2d';ctx.lineWidth=2;for(const [p] of flagged)ctx.strokeRect(p.x-1,p.y-1,p.w+2,p.h+2);}
 return{url:document.getElementById('c').toDataURL('image/png'),issues:flagged.map(([p,f])=>({path:p.path,text:p.text.replace(/<[^>]*>/g,'').slice(0,60),issues:f}))};
}
function images(prims){const out={};for(const p of prims){if(p.file&&!out[p.file]){const f=path.join(root,'probe/ui',p.file+'.png');if(fs.existsSync(f))out[p.file]=dataUrl(f,'image/png');}}return out;}
// The PNG; its `issues` are the text checks (see `text` above).
async function render(page,prims,assets,background,mark){const r=await page.evaluate(([p,i,a,b,m])=>renderInPage(p,i,a,b,m),[prims,images(prims),assets||{},background||null,!!mark]);const png=Buffer.from(r.url.split(',')[1],'base64');png.issues=r.issues;return png;}

module.exports={replay,treePrims,drawPrims,PAGE,renderInPage,images,render,root};
