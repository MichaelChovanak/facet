// Offline botanical plates. The depth buffer and light operate on the
// actual marching-cubes triangles. Only the soil cutaway and type are 2D.
import {createRequire} from 'node:module';
import {fileURLToPath} from 'node:url';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import fs from 'node:fs';
import path from 'node:path';
import {studies,Plant,add,rad,sat,ease} from './plant.mjs';
import {Field} from './field.mjs';
import {sample,colors} from './organs.mjs';
const require=createRequire(import.meta.url);
const {createCanvas}=require('../../../.tools/growth-tools/node_modules/@napi-rs/canvas');
const here=fileURLToPath(new URL('.',import.meta.url));
const work=path.resolve(here,'../../../.tools/growth-tools');
const {max,min,round,sin,cos,PI,sqrt,abs}=Math;
const hex=Object.fromEntries(Object.entries(colors).map(([id,rgb])=>[id,rgb.match(/../g).map(s=>parseInt(s,16))]));
const W=Number(process.env.PLATE_WIDTH||1920), H=W*5/8, ratio=W/1600;
const canvas=createCanvas(W,H), ctx=canvas.getContext('2d');
const pixels=ctx.createImageData(W,H), data=pixels.data, depth=new Float32Array(W*H);
const tri=[0,0,0],tri2=[0,0,0],tri3=[0,0,0];
let yaw=0,pitch=0,cx=0,cy=0,zoom=0,center=0;
function project(p,q){
  const z=p[2]*cos(yaw)-p[0]*sin(yaw);
  q[0]=cx+zoom*(p[0]*cos(yaw)+p[2]*sin(yaw)-center);
  q[1]=cy-zoom*(p[1]*cos(pitch)-z*sin(pitch));
  q[2]=z*cos(pitch)+p[1]*sin(pitch);
}
function draw(a,b,c,m){
  project(a,tri);project(b,tri2);project(c,tri3);
  const x=tri[0],y=tri[1],z=tri[2],u=tri2[0]-x,v=tri2[1]-y,w=tri2[2]-z;
  const i=tri3[0]-x,j=tri3[1]-y,k=tri3[2]-z, area=v*i-u*j;
  if(area<1e-7)return;
  const x0=max(0,Math.ceil(x+min(0,u,i))),x1=min(W-1,Math.floor(x+max(0,u,i)));
  const y0=max(0,Math.ceil(y+min(0,v,j))),y1=min(H-1,Math.floor(y+max(0,v,j)));
  if(x0>x1 || y0>y1)return;
  const nx=w*j-v*k,ny=w*i-u*k,nz=area/zoom;
  const norm=1/sqrt(nx*nx+ny*ny+nz*nz);
  const key=max(0,(-.54*nx+.72*ny+.43*nz)*norm),sky=ny*norm;
  const light=.68+.38*key+.082*sky+.059*max(0,(nx*.89+.41*ny)*norm);
  const rgb=hex[m];
  const rr=rgb[0]*light*(.97+.08*key),gg=rgb[1]*light,bb=rgb[2]*(light*.79+.21);
  const inv=1/area;
  for(let yy=y0;yy<=y1;yy++){
    let h=(i*(yy-y)-j*(x0-x))*inv,l=(v*(x0-x)-u*(yy-y))*inv;
    for(let xx=x0;xx<=x1;xx++,h-=j*inv,l+=v*inv){
      if(h< -1e-6||l< -1e-6||h+l>1.000001)continue;
      const index=xx+yy*W,d=z+h*w+l*k;
      if(d<depth[index])continue;
      depth[index]=d;
      const t=index*4;
      data[t]=rr;data[t+1]=gg;data[t+2]=bb;data[t+3]=255;
    }
  }
}
// Contact shade at overlaps, evaluated in projected space at two radii.
function shade(){
  for(let y=1;y<H-1;y++)for(let x=2;x<W-2;x++){
    const i=x+y*W,d=depth[i];
    if(d===-Infinity)continue;
    let ambient=0;
    for(let k=0;k<10;k++){
      const r=(k<5?7:17)*ratio, angle=k*2.51327;
      const j=i+round(cos(angle)*r)+round(sin(angle)*r)*W;
      const v=(depth[j]-d)*zoom/r;
      if(v>.47&&v<10)ambient+=min(1,v-.47)*.031;
    }
    const t=i*4;
    data[t]*=1-ambient;data[t+1]*=1-ambient*.98;data[t+2]*=1-ambient*.7;
  }
}
const ink='#f3f0db',mute='#b1cbc0',brass='#edbe75';
function text(str,x,y,font,fill=ink,align='left',spacing=0){
  ctx.font=font;ctx.fillStyle=fill;ctx.textAlign=align;
  ctx.letterSpacing=spacing+'px';ctx.fillText(str,x,y);ctx.letterSpacing='0px';
}
function line(x,y,x2,y2,color,width=1){
  ctx.beginPath();ctx.moveTo(x,y);ctx.lineTo(x2,y2);ctx.strokeStyle=color;ctx.lineWidth=width;ctx.stroke();
}
function circle(x,y,r,color){
  ctx.fillStyle=color;ctx.beginPath();ctx.arc(x,y,r,0,PI*2);ctx.fill();
}
function backdrop(){
  const ground=cy/ratio;
  ctx.save();ctx.scale(ratio,ratio);
  const light=ctx.createRadialGradient(740,ground-240,15,770,ground-200,975);
  light.addColorStop(0,'#335c50');light.addColorStop(.53,'#193e38');light.addColorStop(1,'#0c2526');
  ctx.fillStyle=light;ctx.fillRect(0,0,1600,1000);
  const soil=ctx.createLinearGradient(0,ground,0,1000);
  soil.addColorStop(0,'#49372c');soil.addColorStop(.55,'#30251f');soil.addColorStop(1,'#1e1b19');
  ctx.fillStyle=soil;ctx.fillRect(0,ground,1600,1000-ground);
  const groundAt=x=>ground+1.7*sin(.052*x)+2.2*sin(.023*x)+sin(x*.13);
  for(let j=0;j<4;j++){
    ctx.beginPath();
    for(let x=0;x<=1616;x+=16){
      const y=groundAt(x)+[0,8,55,132][j]+j*4*sin((x+300*j)*.0091)+j*1.76*sin(.036*x);
      if(x===0)ctx.moveTo(x,y);else ctx.lineTo(x,y);
    }
    ctx.lineTo(1600,1000);ctx.lineTo(0,1000);ctx.closePath();
    ctx.fillStyle=['#ae854c','#49382c','#281e1c53','#1a17176b'][j];ctx.fill();
  }
  let seed=392;
  const rnd=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
  for(let i=0;i<1050;i++){
    const x=1600*rnd(),y=ground+10+(1000-ground)*rnd()**1.75,r=.33+3*rnd()**3;
    ctx.fillStyle=i%3===0?'#dbaf6c22':'#08070432';
    ctx.beginPath();ctx.moveTo(x-r*1.75,y);ctx.lineTo(x,y-r);ctx.lineTo(x+r*1.6,y-r*.3);
    ctx.lineTo(x+r*.4,y+r*.7);ctx.closePath();ctx.fill();
  }
  const shadow=ctx.createRadialGradient(0,0,.1,0,0,1);
  shadow.addColorStop(0,'#100e0adb');shadow.addColorStop(1,'#160d0b00');
  ctx.translate(800-center*zoom/ratio,ground);ctx.scale(170,12);ctx.fillStyle=shadow;ctx.fillRect(-1,-1,2,2);
  ctx.restore();
}
function overlay(p,frame){
  const s=p.spec,number='0'+(1+studies.indexOf(s));
  ctx.save();ctx.scale(ratio,ratio);
  text('FACET    /    FIELD BOTANY',62,67,'600 17px "Segoe UI"',mute,'left',3.1);
  text(s.name,59,141,'61px Georgia');
  text(s.label,63,181,'italic 26px Georgia',brass);
  text(number+'     /     04',1539,67,'600 18px "Segoe UI"',ink,'right',2.2);
  const meters=zoom/ratio;
  const size=[.1,.25,.5,1,2,5].filter(v=>v*meters<172).at(-1)??.1;
  const baseline=cy/ratio;
  const x=1531,top=baseline-size*meters;
  line(x,top,x,baseline,'#d9e5d2bb',1.4);
  for(let i=0;i<=4;i++)line(x-(i%4===0?13:5),top+i*size*meters/4,x+3,top+i*size*meters/4,'#d9e5d2bb',1.4);
  text(size>=1?size+' m':(size*100)+' cm',x-21,top+6,'19px "Segoe UI"',ink,'right');
  const status=p.events.at(-1);
  circle(70,899,5,brass);
  text(status.title,91,907,'29px Georgia',ink);
  text('ROOTS',1537,baseline+41,'600 14px "Segoe UI"','#cfb28c','right',2.6);
  const t=frame/(s.frames-1);
  line(64,945,1536,945,'#bca6884a',2);
  line(64,945,64+t*1472,945,brass,3);
  for(const e of p.events)circle(64+1472*e.frame/(s.frames-1),945,3.7,'#f4d195');
  circle(64+t*1472,945,5.8,ink);
  ctx.restore();
}
// Look ahead and ease the camera out as the specimen fills the plate.
// Never zoom back in when a trunk is removed. The same scale shows recovery.
function framing(spec){
  const p=new Plant(spec),frames=[];
  let upper=spec.pitch*15,lower=spec.pitch*10;
  for(let i=0;i<spec.frames;i++){
    if(i&&i<=spec.frames-spec.hold)p.tick();
    const x=p.shoot, foliage=p.leaves.length>2;
    let top=0;
    for(const a of p.axes){
      if(a.root){
        lower=max(lower,-a.tip[1]+.22);
      }else{
        const extra=p.woody?(a.complete?1.46:foliage?.92:.46):p.climber?.98:.43;
        top=max(top,a.tip[1]+extra);
      }
    }
    if(spec.id==='star'&&x){
      top=max(top,x.tip[1]+1.38*ease((x.length-1.08)/1.4),1.9*ease(x.age/.69));
    }
    if(p.climber)top=max(top,6.06*ease(p.time/6.9));
    upper=max(upper,top);
    frames.push([upper,lower]);
  }
  return frames.map((_,i)=>{
    let a=0,b=0,total=0;
    for(let j=-27;j<=27;j++){
      const [up,down]=frames[min(frames.length-1,max(0,i+j+14))];
      const weight=28-abs(j);
      a+=up*weight;b+=down*weight;total+=weight;
    }
    const span=(a+b)/total;
    const scale=824/span;
    return [scale,89+a/total*scale];
  });
}
function render(p,i,framing,field){
  const [k,ground]=framing[i];
  cx=W*.50;cy=ratio*ground;zoom=k*ratio;
  center=p.climber?.61*ease(p.time/3.6):0;
  yaw=.08+.26*ease(i/p.spec.frames);
  pitch=.095+(p.spec.id==='star'?.32:.084)*ease(i/p.spec.frames);
  backdrop();
  sample(p,field);
  depth.fill(-Infinity);data.fill(0);
  field.triangles(draw);shade();
  layer.getContext('2d').putImageData(pixels,0,0);
  ctx.drawImage(layer,0,0);overlay(p,i);
}
const layer=createCanvas(W,H);
async function film(spec,stills){
  const p=new Plant(spec),poses=framing(spec),field=new Field(spec.pitch);
  let ff,done;
  if(!stills.length){
    const exe=process.env.FFMPEG||'ffmpeg';
    ff=spawn(exe,['-hide_banner','-loglevel','error','-y','-f','rawvideo','-pixel_format','rgba','-video_size',W+'x'+H,
      '-framerate','24','-i','-','-an','-vf','scale=1440:900:flags=lanczos,format=yuv420p','-c:v','libx264',
      '-preset','fast','-crf','16','-threads','4','-movflags','+faststart',path.join(here,spec.id+'.mp4')],{stdio:['pipe','inherit','inherit']});
    done=once(ff,'close');
  }
  for(let i=0;i<spec.frames;i++){
    if(i&&i<=spec.frames-spec.hold)p.tick();
    if(stills.length&&!stills.includes(i))continue;
    render(p,i,poses,field);
    if(!ff){
      fs.writeFileSync(path.join(work,spec.id+'-'+i+'.png'),canvas.toBuffer('image/png'));
      field.save(path.join(work,spec.id+'-'+i+'.field'));
    }else if(!ff.stdin.write(canvas.data()))await once(ff.stdin,'drain');
  }
  if(ff){
    ff.stdin.end();
    if((await done)[0]!==0)throw Error('Video encoding failed');
  }
  console.log(spec.id,p.events.map(e=>e.title+' @ '+e.frame).join(', '));
}
const id=process.argv[2]||'all';
const selected=studies.filter(s=>s.id===id || id==='all');
if(!selected.length)throw Error('Use star, vine, tree, cut or all');
for(const spec of selected)await film(spec,process.argv.slice(3).map(Number));
