// Headless study renderer. Read the same corner table as Facet and keep
// signed i8 density/material pairs so any frame can be inspected as a .field.
import fs from 'node:fs';
import {add,scale,rad,sat} from './plant.mjs';
const source=fs.readFileSync(new URL('../../../../crates/facet/src/tables.rs',import.meta.url),'utf8');
const table=JSON.parse(source.split(' = ')[1].split(';')[0].replace(/,\s*\]/g,']'));
const corners=[[0,0,0],[1,0,0],[1,1,0],[0,1,0],[0,0,1],[1,0,1],[1,1,1],[0,1,1]];
const edges=[[0,1],[1,2],[2,3],[3,0],[4,5],[5,6],[6,7],[7,4],[0,4],[1,5],[2,6],[3,7]];
const N=160,H=180,S=N*N,X=N/2,Y=48,base=Y*S+X*N+X;
const delta=corners.map(([x,y,z])=>x+N*z+S*y);
const {min,max,abs,sqrt,sin,cos,PI,pow}=Math;
const cross=([a,b,c],[x,y,z])=>[b*z-c*y,c*x-a*z,a*y-b*x];
export class Field {
  constructor(step){
    this.step=step; this.q=new Int8Array(S*H);this.mat=new Uint8Array(S*H);
    this.low=new Int16Array(H*N);this.high=new Int16Array(H*N);
    this.clear();
  }
  clear(){this.q.fill(-127);this.mat.fill(0);this.low.fill(N);this.high.fill(-1);}
  stamp(a,b,r,m,fn) {
    const v=this.step;
    const lo=a.map((w,i)=>Math.floor((min(w,b[i])-r)/v)-1);
    const hi=a.map((w,i)=>Math.ceil((max(w,b[i])+r)/v)+1);
    for(let y=max(-Y+1,lo[1]);y<=min(H-Y-2,hi[1]);y++){
      const dy=y*v-a[1];
      for(let z=max(-X+1,lo[2]);z<=min(X-2,hi[2]);z++){
        const dz=z*v-a[2],k0=base+y*S+z*N;
        const row=(y+Y)*N+z+X;
        for(let x=max(1-X,lo[0]);x<=min(X-2,hi[0]);x++){
          const k=k0+x,d=Math.round(fn(x*v-a[0],dy,dz)*63.5/v);
          if(d>this.q[k]){
            this.q[k]=min(127,d);this.mat[k]=m;
            if(d>0){
              this.low[row]=min(this.low[row],x+X);this.high[row]=max(this.high[row],x+X);
            }
          }
        }
      }
    }
  }
  stem(a,b,r,s,m){
    const [i,j,k]=add(b,scale(a,-1)),inv=1/(i*i+j*j+k*k||1);
    this.stamp(a,b,max(r,s),m,(x,y,z)=>{
      const t=sat((x*i+y*j+z*k)*inv);
      return r+(s-r)*t-sqrt((x-i*t)**2+(y-j*t)**2+(z-k*t)**2);
    });
  }
  ball(p,w,h,d,m){
    if(min(w,h,d)<.001)return;
    this.stamp(p,p,max(w,h,d),m,(x,y,z)=>min(w,h,d)*(1-sqrt(x*x/(w*w)+y*y/(h*h)+z*z/(d*d))));
  }
  // A leaf expands along the midrib, folds open, then tips down under
  // its own weight. The tilt is independent for each attached organ.
  blade(a,angle,length,tilt,width,h,arch,fold,m,round=.66){
    if(length<.006||width<.002)return;
    const dir=rad(angle,cos(tilt),sin(tilt)),side=rad(angle+PI/2,1);
    const normal=cross(side,dir);
    const end=add(a,scale(dir,length));
    const [i,j,k]=dir,[u,,w]=side,[l,b,c]=normal;
    this.stamp(a,end,max(width,abs(arch)+abs(fold))+h,m,(x,y,z)=>{
      const t=sat((i*x+j*y+k*z)/length),o=abs(u*x+w*z),wave=4*t*(1-t);
      const breadth=width*pow(wave,round)*(.79+.41*t);
      const depth=h*(.54+.46*wave);
      const dist=l*x+b*y+c*z-arch*wave-fold*o/width;
      return min(breadth-o+.06*h,depth-abs(dist),min(i*x+j*y+k*z,length-i*x-j*y-k*z)+h*.35);
    });
  }
  save(file){
    const rows=[];
    for(let i=0;i<this.low.length;i++)if(this.high[i]>=0)rows.push(i);
    const zs=rows.map(i=>i%N);
    const lo=[min(...rows.map(i=>this.low[i]))-2,Math.floor(rows[0]/N)-2,min(...zs)-2];
    const hi=[max(...rows.map(i=>this.high[i]))+2,Math.floor(rows.at(-1)/N)+2,max(...zs)+2];
    if(lo.some(x=>x<0)||hi.some((x,i)=>x>=(i===1?H:N)))throw Error('Plant exceeds sample box');
    const size=lo.map((x,i)=>hi[i]-x+1);
    const data=Buffer.alloc(24+2*size[0]*size[1]*size[2]);
    [lo[0]-X,lo[1]-Y,lo[2]-X,...size].forEach((n,i)=>data.writeInt32LE(n,4*i));
    let j=24;
    for(let y=lo[1];y<=hi[1];y++)for(let z=lo[2];z<=hi[2];z++)for(let x=lo[0];x<=hi[0];x++){
      const k=x+N*z+S*y;
      data[j++]=this.q[k];data[j++]=this.mat[k];
    }
    fs.writeFileSync(file,data);
  }
  triangles(draw){
    const q=this.q, mat=this.mat, v=this.step;
    const vals=new Int8Array(8),pts=edges.map(()=>[0,0,0]),counts=new Uint8Array(256);
    for(let y=0;y<H-1;y++)for(let z=0;z<N-1;z++){
      const row=y*N+z;
      const lo=min(this.low[row],this.low[row+1],this.low[row+N],this.low[row+N+1])-1;
      const hi=max(this.high[row],this.high[row+1],this.high[row+N],this.high[row+N+1]);
      for(let x=lo;x<=hi;x++){
        const k=x+row*N;
        let mask=0;
        for(let i=0;i<8;i++){
          const val=vals[i]=q[k+delta[i]];
          if(val>0)mask|=1<<i;
        }
        if(!mask||mask===255)continue;
        let m=0,n=0;
        for(let i=0;i<8;i++)if(vals[i]>0)counts[mat[k+delta[i]]]++;
        for(let i=0;i<8;i++)if(vals[i]>0){
          const id=mat[k+delta[i]];
          if(counts[id]>n){m=id;n=counts[id];}
          counts[id]=0;
        }
        for(let e=0;e<12;e++){
          const a=edges[e][0],b=edges[e][1];
          if((vals[a]>0)===(vals[b]>0))continue;
          const t=vals[a]/(vals[a]-vals[b]),c=corners[a],d=corners[b];
          const p=pts[e];
          p[0]=(x-X+c[0]+t*(d[0]-c[0]))*v;
          p[1]=(y-Y+c[1]+t*(d[1]-c[1]))*v;
          p[2]=(z-X+c[2]+t*(d[2]-c[2]))*v;
        }
        const tri=table[mask];
        for(let i=0;tri[i]>=0;i+=3)draw(pts[tri[i]],pts[tri[i+2]],pts[tri[i+1]],m);
      }
    }
  }
}
