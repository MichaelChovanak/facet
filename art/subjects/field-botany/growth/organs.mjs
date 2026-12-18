// Geometry for the three authored growth strategies. Every shape goes
// through the same density union, including seed coats and exposed roots.
import {add,phi,rad,up,sat,ease} from './plant.mjs';
const {sin,cos,min,max,PI}=Math, TAU=2*PI;
export const colors={
  24:'154d41',25:'19735a',26:'30935d',27:'57ac5c',28:'83c653',
  29:'acdc56',30:'d2eb77',31:'155256',32:'278873',33:'66b67b',34:'9cce75',
  35:'f6df94',36:'e9ae67',37:'f7cb7c',38:'ae6e41',39:'673727',
  40:'527f55',41:'669742',42:'92b84e',43:'ffe586',
  88:'c7394b',89:'ee5637',90:'ff9126',91:'ffba24',92:'ffe780',93:'fff5bc',
  94:'ffaca0',95:'fa6e73',96:'e74a60',97:'a52c44',98:'bf483e',
  99:'ff9639',100:'e9bc58',101:'e3682f',102:'fa8758',103:'ff4652',
  104:'633f30',105:'946040',106:'c08248',107:'d7995a',108:'f6c276',109:'787567'
};

function seed(p,f){
  const t=p.time,k=p.spec.pitch*(p.woody?2.55:3.1);
  const split=ease(t/.44),size=k*(.79+.21*p.water)*(1-ease((t-.43)/1.05));
  if(size<=0)return;
  for(const sign of [-1,1]){
    const x=sign*(.36+split*.73)*size;
    const at=[x,-.28*size,.08*size];
    f.ball(at,.71*size,.74*size,.74*size,sign>0?38:106);
    f.ball(add(at,[-sign*.14*size,.28*size,0]),.49*size,.56*size,.56*size,107);
  }
  f.ball([0,-.22*size,.08*size],size*.33,size*.71,size*.69,35);
}

function foliage(p,f,l){
  const {axis,index,angle:a,age,form}=l;
  const at=axis.points[index],v=f.step;
  const cot=form==='seed',basal=form==='basal',heart=form==='heart';
  const t=ease(age/(basal?.99:cot?.53:.75));
  const fade=cot?1-ease((age-1.22)/1.02):form==='young'?1-ease((age-2.55)/1.44):1;
  const s=t*fade,L=l.size*s;
  if(L<.025)return;
  const start=add(at,rad(a,.11*L,(cot?.46:.25)*L));
  const tilt=(cot?.21:basal?.22+.3*cos(a*4):heart?-.29:.13+.25*cos(a))+(1-t)*1.08;
  const color=cot?29:basal?([25,32,26][Math.round(a/phi)%3]):heart?([25,26,28][Math.floor(index/4)%3]):(index%2?27:26);
  f.stem(at,start,1.1*v*min(1,s*4),v*.95*min(1,s*4),26);
  f.blade(start,a,L,tilt,L*(basal?.24:heart?.45:.34),min(v*1.32,L*.23),L*.18,-L*(.062+.22*(1-t)),color,heart?.46:.69);
  if(heart&&s>.32){
    // Stiff midrib. Kept close to the blade so it carries the leaf.
    let u=start;
    for(let j=1;j<=5;j++){
      const b=j*.155;
      const pt=add(start,rad(a,L*(cos(tilt)*b-sin(tilt)*.18*4*b*(1-b)),L*(sin(tilt)*b+cos(tilt)*.18*4*b*(1-b))));
      f.stem(u,pt,v*.93,v*.83,28);u=pt;
    }
  }
}
function flower(f,p,a){
  const center=a.tip,t=a.since??0;
  const growth=ease((a.length/a.limit-.69)/.31);
  if(growth===0)return;
  const r=growth*(.17+.21*ease(t/.56));
  f.ball(center,r,r*.84,r,26);
  for(let i=0;i<5;i++){
    const open=ease((t+.02)/.7);
    f.blade(center,i*TAU/5,.83*growth,1.34-1.72*open,.20*growth,.058,.08,.032,27);
  }
  for(let layer=0;layer<2;layer++){
    const n=layer?5:7;
    for(let j=0;j<n;j++){
      const angle=.1+TAU*j/n+layer*.46;
      const progress=t-.14*layer-.055*cos(j*phi);
      const u=ease((progress-.04)/1.03);
      const rise=ease((progress+.37*growth)/.75);
      if(rise<=.01)continue;
      const L=rise*(.61+(layer?1.1:1.58)*u);
      const tilt=1.4-u*(layer?.94:1.48)+.045*cos(3*angle);
      const base=add(center,up(rise*(layer?.14:.05)));
      const m=layer?96:95;
      f.blade(base,angle,L,tilt,(.16+.39*u)*rise,.068*rise,.27*u,.15-.19*u,m,.58);
      // The outside whorl has a lighter, cupped lip.
      if(!layer&&u>.1){
        const rib=add(base,rad(angle,L*.55*cos(tilt)-.265*u*sin(tilt),L*.55*sin(tilt)+.265*u*cos(tilt)));
        f.blade(rib,angle,L*.49,tilt-.24*u,.41*rise*u,.067*rise,.05,-.04,94,.61);
      }
    }
  }
  const disc=ease((t-.4)/.71);
  if(disc>0){
    const head=add(center,up(.19+.42*disc));
    f.stem(center,head,.21*disc,.31*disc,90);
    f.ball(head,.53*disc,.45*disc,.53*disc,91);
    f.ball(add(head,up(.18*disc)),.38*disc,.36*disc,.38*disc,92);
    for(let i=0;i<9;i++)f.ball(add(head,rad(i*TAU/9,.45*disc,.10*disc)),.14*disc,.18*disc,.14*disc,90);
  }
}

function vine(p,f,a){
  if(!p.caught)return;
  // Short holdfasts reach the post from each new turn. The post itself
  // is scenery and never contributes to the plant's resource budget.
  for(let i=p.contactJoint;i<a.points.length-1;i+=4){
    const node=a.points[i], pole=p.env.support(node[1]);
    if(!pole)continue;
    const t=ease((a.length-i*p.step)/.39);
    const end=node.map((v,j)=>v+(pole[j]-v)*t*.78);
    f.stem(node,end,.073*t,.058*t,27);
  }
  if(!a.complete)return;
  for(let i=0;i<3;i++){
    const bloom=ease((a.since-i*.14)/.84);
    if(!bloom)continue;
    const start=a.points.at(-1-i*6);
    const angle=i===0?.23:i===1?2.88:1.32;
    const head=add(start,rad(angle,.66*bloom,.55*bloom));
    f.stem(start,head,.086*bloom,.07*bloom,27);
    f.ball(head,.2*bloom,.29*bloom,.2*bloom,99);
    for(let j=0;j<5;j++)f.blade(head,j*TAU/5,.49*bloom,1.23-.91*bloom,.185*bloom,.068,.06,.02,j%2?90:91,.54);
    f.ball(add(head,up(.24*bloom)),.153*bloom,.18*bloom,.153*bloom,92);
  }
}
function crown(f,a){
  if(!a.complete||a.scar)return;
  const main=a.kind==='leader'||a.kind==='fork',small=a.kind==='twig';
  const size=(main?1.37:small?.88:1.21);
  // Each terminal bud bursts separately. The lower leaf pads darken
  // beneath a new layer of yellow-green sun leaves.
  for(let j=0;j<6;j++){
    const angle=phi*j+a.angle+1.19*a.id;
    const s=size*ease((a.since-.066*j)/.68);
    if(!s)continue;
    const center=add(a.tip,rad(angle,j===0?0:s*.62,s*(.29+.16*cos(j*1.8))));
    const dark=main?26:small?25:24,bright=main?28:small?27:26;
    f.ball(center,s*.88,s*.42,s*.81,dark);
    f.ball(add(center,rad(angle,.044*s,s*.235)),s*.72,s*.38,s*.69,bright);
    if(j%2===0)f.ball(add(center,up(s*.41)),s*.48,s*.26,s*.52,bright+1);
  }
}

export function sample(p,f){
  f.clear();
  const v=f.step;
  if(p.climber && p.env.support){
    for(let i=0;i<38;i++){
      const h=.155*i;
      f.stem(p.env.support(h),p.env.support(h+.155),.19-.014*h,.19-.014*(h+.155),109);
    }
  }
  seed(p,f);
  for(const a of p.axes){
    const woody=p.woody&&!a.root;
    const m=a.root?(a.kind==='tap'?36:37):woody?105:25;
    const r=(j)=>{
      const portion=j/max(1,a.points.length-1);
      const age=a.age-portion*a.length/a.speed;
      const thick=ease(age/(a.kind==='leader'?6.2:woody?4.2:.84));
      return v*.92+(a.radius-v*.92)*thick*(1-portion*(a.root?.7:woody?.59:.22));
    };
    for(let i=1;i<a.points.length;i++){
      f.stem(a.points[i-1],a.points[i],r(i-1),r(i),m);
    }
    if(a.root){
      if(!a.complete)f.ball(a.tip,v*1.02,v*1.15,v*1.02,35);
    }else if(a.kind==='stem')flower(f,p,a);
    else if(a.kind==='vine')vine(p,f,a);
    else if(a.scar)f.ball(add(a.tip,up(r(a.points.length-1)*.57)),r(a.points.length-1)*1.04,.12,r(a.points.length-1)*1.04,108);
    else crown(f,a);
  }
  for(const leaf of p.leaves)foliage(p,f,leaf);
}
