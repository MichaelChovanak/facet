// Plant study. Sample solid volumes directly on Facet's quarter-meter grid.
// No mesh generation here. A lattice consists solely of i8 density and u8 material.
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
export const out = fileURLToPath(new URL('../../.tools/field-botany/', import.meta.url));
fs.mkdirSync(out,{recursive:true});
export const step = .25;
export const {sin,cos,PI,abs,min,max,pow,sqrt}=Math, turn=2*PI, phi=2.39996323;
export const add=([x,y,z],[u,v,w])=>[x+u,y+v,z+w];
export const mul=([x,y,z],k)=>[x*k,y*k,z*k];
export const up=[0,1,0], origin=[0,0,0];
export const radial=(angle,length,y=0)=>[cos(angle)*length,y,sin(angle)*length];
export const polar=(p,a,l,y=0)=>add(p,radial(a,l,y));
const dot=([x,y,z],[i,j,k])=>x*i+y*j+z*k;
const unit=v=>mul(v,1/(Math.hypot(...v)||1));
const cross=([x,y,z],[i,j,k])=>[y*k-z*j,z*i-x*k,x*j-y*i];
const clamp=t=>min(1,max(0,t));
const N=100,H=120,S=N*N,centre=N/2,base=8;
const q=new Int8Array(S*H), mat=new Uint8Array(S*H);
let low,high,off,scale;
export function start(offset=[0,0,0],factor=1){
  q.fill(-127); mat.fill(0); low=[N,H,N];high=[0,0,0];off=offset;scale=factor;
}
// Bounded union. A primitive reports depth in metres, positive inside, and
// can vary material within its volume. The deepest shape owns each sample.
function stamp(a,b,r,fn){
  const lo=[], hi=[];
  for(let i=0;i<3;i++){
    const mid=i===1?base:centre;
    lo[i]=max(0,Math.floor(((min(a[i],b[i])-r)*scale+off[i]-.5)/step)+mid);
    hi[i]=min((i===1?H:N)-1,Math.ceil(((max(a[i],b[i])+r)*scale+off[i]+.5)/step)+mid);
  }
  for(let y=lo[1];y<=hi[1];y++)for(let z=lo[2];z<=hi[2];z++)for(let x=lo[0];x<=hi[0];x++){
    const k=x+z*N+y*S;
    const d=fn(((x-centre)*step-off[0])/scale-a[0],((y-base)*step-off[1])/scale-a[1],((z-centre)*step-off[2])/scale-a[2]);
    const v=Math.round(d*scale*63.5/step);
    if(v>q[k]){
      q[k]=min(v,127);mat[k]=paint;
      if(v>0){
        low[0]=min(low[0],x);low[1]=min(low[1],y);low[2]=min(low[2],z);
        high[0]=max(high[0],x);high[1]=max(high[1],y);high[2]=max(high[2],z);
      }
    }
  }
}
let paint=24;
// Hand-route a support across face neighbours for a fine grass blade or pedicel.
// A single row of positive samples can hold a narrower axis than a round stamp.
export function shoot(vertices,m,root=30,tip=9){
  let previous;
  let count=0;
  const keys=[];
  for(const vertex of vertices){
    const g=vertex.map((v,i)=>Math.round((v+off[i])/step));
    if(!previous)previous=g.slice();
    const delta=g.map((v,i)=>v-previous[i]);
    const length=delta.reduce((n,v)=>n+abs(v),0);
    if(!keys.length)keys.push(previous.slice());
    const times=[];
    delta.forEach((d,i)=>{for(let j=0;j<abs(d);j++)times.push([(j+.5)/abs(d),i]);});
    times.sort((a,b)=>a[0]-b[0]);
    for(let k=0;k<length;k++){
      const i=times[k][1];
      previous[i]+=Math.sign(delta[i]);
      keys.push(previous.slice());
    }
  }
  for(const g of keys){
    const s=count++/max(keys.length-1,1);
    const p=g.map((v,i)=>v*step-off[i]);
    rod(p,(root+(tip-root)*s)*step/63.5,typeof m==='function'?m(s):m);
  }
}
export function limb(a,b,r,s,material){
  const [i,j,k]=add(b,mul(a,-1)), d=1/(i*i+j*j+k*k||1);
  paint=material;
  stamp(a,b,max(r,s),(x,y,z)=>{
    const t=clamp((x*i+y*j+z*k)*d);
    return r+(s-r)*t-sqrt((x-i*t)**2+(y-j*t)**2+(z-k*t)**2);
  });
}
export function ball(p,w,h,d,m){
  paint=m;
  stamp(p,p,max(w,h,d),(x,y,z)=>min(w,h,d)*(1-sqrt((x/w)**2+(y/h)**2+(z/d)**2)));
}
export function rod(p,r,m){ball(p,r,r,r,m);}
export function curve(fn,n,r,s,m){
  let p=fn(0);
  for(let i=1;i<=n;i++){
    const t=i/n,b=fn(t);
    limb(p,b,r+(s-r)*(i-1)/n,r+(s-r)*t,m);p=b;
  }
  return p;
}
// A swept, solid leaf. Distance along the chord parameterizes the bend,
// width, taper, fold, marginal cuts and the transition between two pigments.
// Width and thickness are HALF axes. A cambered midrib carries the load.
export function blade(a,b,w,h,m,opts={}){
  const {arch=0,fold=0,roll=0,bias=0,scallop=0,ribs=4,tip=m,edge=m,
    stripe=m,band=.73,side=null,skew=0,point=.73,vein=0}=opts;
  const span=add(b,mul(a,-1)),L=Math.hypot(...span),axis=unit(span);
  const u0=unit(side|| (abs(axis[1])>.9999?[1,0,0]:cross(up,axis)));
  const v0=unit(cross(axis,u0)),u=add(mul(u0,cos(roll)),mul(v0,sin(roll))),v=unit(cross(axis,u));
  const [dx,dy,dz]=axis,[ux,uy,uz]=u,[vx,vy,vz]=v;
  const mid=t=>add(add(a,mul(span,t)),mul(add(mul(v,arch),mul(u,skew)),4*t*(1-t)));
  curve(s=>mid(.88*s),max(3,Math.ceil(L*2)),.244,.208,m);
  stamp(a,b,w+abs(arch)+abs(fold)+h+abs(skew),(x,y,z)=>{
    const along=x*dx+y*dy+z*dz,t=clamp(along/L);
    const wave=4*t*(1-t),u=x*ux+y*uy+z*uz-skew*wave;
    const span=w*pow(wave,point)*(1+bias*(2*t-1));
    const width=.035+span*(1-scallop*pow(.5+.5*cos(t*turn*ribs+(u<0?.6:0)),2));
    const sideDist=abs(u)/width;
    const thick=h*(.32+.68*pow(wave,.38));
    const y0=x*vx+y*vy+z*vz-arch*wave-fold*min(1.2,abs(u)/w);
    const depth=thick*(1-.34*min(1,sideDist)) + vein*max(0,1-abs(u)/.25);
    const cap=min(along,L-along);
    paint=t>band?tip:sideDist>.67?edge:abs(u)<.13?stripe:m;
    return min(cap+.065,width-abs(u),depth-abs(y0));
  });
}
// Cull fragments that cannot reach the soil through a face-connected core.
// Preserve a skin of weak samples, with the same threshold as query::SLIVER.
export function save(id,write=true){
  if(low.some(v=>v<2)||high.some((v,i)=>v>=(i===1?H:N)-2))throw Error('Clipped '+id+' '+low+' '+high);
  const seen=new Uint8Array(q.length),queue=new Int32Array(q.length);
  let tail=0,removed=0,total=0;
  for(let i=0;i<=(base+1)*S-1;i++)if(q[i]>6){seen[i]=1;queue[tail++]=i;}
  const dirs=[1,-1,N,-N,S,-S];
  for(let i=0;i<tail;i++)for(const d of dirs){
    const k=queue[i]+d;
    if(!seen[k]&&q[k]>6){seen[k]=1;queue[tail++]=k;}
  }
  const lo=low.map(k=>k-2), hi=high.map(k=>k+2), size=hi.map((k,i)=>k-lo[i]+1);
  const data=Buffer.alloc(24+size[0]*size[1]*size[2]*2);
  const start=[lo[0]-centre,lo[1]-base,lo[2]-centre];
  [...start,...size].forEach((v,i)=>data.writeInt32LE(v,i*4));
  let n=24;
  for(let y=lo[1];y<=hi[1];y++)for(let z=lo[2];z<=hi[2];z++)for(let x=lo[0];x<=hi[0];x++){
    const k=x+z*N+y*S;
    if(q[k]>0){
      total++;
      if(!seen[k]&&(q[k]>6||!dirs.some(d=>seen[k+d]))){removed++;q[k]=-8;}
      // Keep the supported skin just above the breakaway threshold so
      // carving never leaves a positive but uncollectable speck behind.
      else q[k]=max(7,q[k]);
    }
    data.writeInt8(q[k],n++);data[n++]=mat[k];
  }
  if(write) fs.writeFileSync(path.join(out,id+'.field'),data);
  return {id,span:size.map(v=>+(step*(v-5)).toFixed(2)),top:(high[1]-base)*step,total,removed};
}
