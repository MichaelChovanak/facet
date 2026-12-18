// Field botany. Each number selects a designed study. Run with Node from any directory.
import {start,save,out,turn,phi,cos,sin,max,min,abs,PI,add,mul,up,origin as O,radial as R,polar as P,limb as stem,ball,rod,curve,blade as leaf} from './field.mjs';
import fs from 'node:fs';
import {shoot} from './field.mjs';
import path from 'node:path';

// Assign existing leaf, bloom and bark IDs, preserving the engine's material semantics.
const [ink,sea,jade,fern,pea,lime,acid,blue,teal,ice,smoke,cream,plum,berry,rust,bronze,sage,moss,gold,lemon]=Array.from({length:20},(_,i)=>24+i);
const [scarlet,flame,amber,pollen,butter,white,blush,pink,magenta,wine,violet,lilac,sky,indigo,apricot,coral]=Array.from({length:16},(_,i)=>88+i);
const [umber,wood,cinnamon,honey,bone,birch]=[104,105,106,107,108,109];
const swatches={
  24:'103f38 116353 19805b 358943 65a83e 9ccc39 d4e652 285366 208887 6bc7ac 83b096 e0e8a4 45203b 89244a be5030 c48441 619775 597032 b9be37 ffde67',
  88:'cf2c35 fe5722 ff9418 ffc22b ffe682 fff1c7 ffb5a2 f35a77 d92764 88163c 8053ba c190eb 57c5f1 443888 fa8758 ff4652',
  104:'462c29 64402e 8b4930 a96934 ca965e dabb83'
};
fs.writeFileSync(path.join(out,'palette.txt'),Object.entries(swatches).flatMap(([base,c])=>c.split(' ').map((hex,i)=>(+base+i)+' '+hex)).join('\n'));
const Y=y=>[0,y,0], lift=(p,y)=>add(p,Y(y));
function tuft(p,n,width,h,w,col,tips=col,rot=0,depth=.21){
  for(let i=0;i<n;i++){
    const a=rot+i*phi,f=i/n;
    leaf(p,P(p,a,width*(.44+.56*f),h*(1-.65*f)),w,depth,i%3===0?col:tips,
      {arch:width*.17,fold:.11,roll:sin(i*12)*.32,point:.85,tip:tips,band:.8});
  }
}
function petal(p,n,r,dy,w,m,tip,arch,rot=.1,fold=.1){
  for(let i=0;i<n;i++){
    const a=rot+turn*i/n;
    leaf(p,P(p,a,r,dy+.08*cos(a*5)),w,.23,m,{arch,tip,fold,bias:.18,point:.56,band:.66,roll:.12*cos(a*3)});
  }
}
function head(p,r,m,top){
  ball(p,r,r*.85,r,m);ball(lift(p,r*.5),r*.66,r*.63,r*.66,top);
}
function basal(n,r,h,w,m,t){tuft(Y(-.18),n,r,h,w,m,t);}
function fan(p,minA,maxA,n,r,width,a,m,t,depth=.22){
  for(let i=0;i<n;i++){
    const f=i/(n-1),b=minA+(maxA-minA)*f;
    const l=r*(1+.1*sin(i*7.1));
    leaf(p,P(p,a,l*sin(b),l*cos(b)),width,depth,i%2?t:m,
      {arch:.15,side:R(a+PI/2,1),bias:.32,point:.65,tip:t,roll:.45*cos(i*4)});
  }
}
function frond(p,a,l,h,bend,n,w,m,t){
  const at=s=>P(p,a,l*s,h*s+bend*4*s*(1-s));
  curve(at,10,.265,.238,m);
  for(let i=0;i<n;i++)for(const sign of [-1,1]){
    const s=.16+.73*(i+(sign===1?.32:0))/n, d=w*(1-.54*s);
    const b=at(s);
    leaf(b,P(b,a+sign*(1.03+.32*s),d,.02+(.18-.5*s)*d),.32,.184,i%2?t:m,
      {arch:.13,fold:.04,roll:sign*.34,tip:t,point:.73});
  }
  leaf(at(.79),P(at(1),a,.48,-.17),.37,.2,t);
}
function roots(p,r,m,n=5){
  for(let j=0;j<n;j++){
    const a=j*turn/n+.3;
    curve(t=>P(p,a,t*r,1.75*(1-t)**2-.22),5,.4,.22,m);
  }
}
function pendant(p,len,dx,rot,m,t,fruit){
  const at=s=>P(p,rot,dx*s+.22*sin(6*s),-len*s);
  curve(at,10,.252,.226,m);
  const n=Math.floor(len/.66);
  for(let i=1;i<=n;i++){
    const b=at(i/(n+1));
    leaf(b,P(b,rot+(i%2?0:PI),.63,-.76),.38,.19,i%2?t:m,{arch:.13,point:.6});
  }
  if(fruit)ball(at(1),.34,.49,.34,fruit);
}
function stalk(p,r=.245,col=sea){stem(Y(-.25),p,r,r*.9,col);return p;}
function study(id){
  switch(id){
  // Rosettes
  case 1:{
    for(let j=0;j<3;j++){
      const n=[8,6,4][j];
      for(let i=0;i<n;i++){
        const a=turn*i/n+.37+j*.51;
        leaf(Y(-.17+j*.12),R(a,2.38-j*.64,1.2+j*.91+.18*sin(i*13)),
          .53-j*.052,.235,[sea,jade,pea][j],{arch:.19,fold:.2,edge:lime,tip:acid,band:.87,roll:.15*sin(i)});
      }
    }break;}
  case 2:{
    basal(10,2.3,2.35,.63,ink,teal);
    const c=stalk(Y(1.06));
    petal(c,7,1.5,.87,.55,berry,scarlet,.32,.18);
    petal(lift(c,.23),6,1.03,1.42,.46,scarlet,flame,.22,.5);
    petal(lift(c,.42),5,.61,1.75,.32,amber,pollen,.1);
    break;}
  case 3:{
    for(let i=0;i<13;i++){
      const a=i*phi+.6,s=i/12,p=R(a,.32,.4);
      stem(Y(-.24),p,.25,.22,blue);
      leaf(p,R(a,1.09+1.45*s,3.31-2.77*s),.74,.26,i%3?teal:sea,
        {arch:.46,fold:-.22,tip:ice,bias:.42,roll:.3*cos(a),band:.66,point:.5,edge:sage});
    }break;}
  case 4:{
    basal(11,2.33,1.42,.64,plum,berry);
    for(let i=0;i<8;i++){
      const a=i*phi,h=3.34-.17*i;
      leaf(Y(-.19),R(a,.57+.16*i,h),.5,.23,berry,
        {arch:-.3,fold:.14,tip:apricot,edge:rust,band:.79,roll:.12*sin(a)});
    }break;}
  // Flowers
  case 5:{
    basal(6,1.8,1.64,.43,sea,jade);
    const top=stalk(Y(2.45));
    petal(top,7,2.28,.08,.52,pink,blush,.42);
    petal(lift(top,.06),5,1.56,.83,.54,magenta,pink,.21,.52);
    head(lift(top,.66),.65,amber,butter);break;}
  case 6:{
    basal(6,1.88,2.1,.52,teal,ice);
    for(let i=0;i<3;i++){
      const a=.22+i*2.65,h=3.5-i*.48;
      const p=curve(t=>R(a,t*t*1.39,h*t-.18),8,.265,.248,sea);
      const c=P(p,a,.18,-.5);
      stem(p,c,.23,.24,jade);
      for(let j=0;j<6;j++){
        const b=turn*j/6;
        leaf(p,P(c,b,.63,-.96-.09*cos(3*b)),.38,.21,violet,
          {arch:.12,tip:lilac,band:.58,point:.47});
      }rod(lift(c,-.82),.28,butter);
    }break;}
  case 7:{
    basal(8,2.17,2.49,.54,ink,fern);
    curve(t=>[t*.4,4.12*t-.2,0],6,.26,.2,sea);
    for(let i=0;i<8;i++){
      const a=.26+i*PI+.38*sin(i*5),f=i/8;
      const p=[.16+.21*f,1.45+f*2.55,0];
      leaf(p,P(p,a,1.42-.76*f,.66),.53-.15*f,.28,i<5?scarlet:flame,{arch:-.13,tip:amber,roll:.31,band:.67,bias:.1});
    }break;}
  case 8:{
    basal(6,1.86,1.86,.71,sea,pea);
    const p=stalk(Y(2));
    petal(p,6,1.82,1.24,.69,white,butter,-.39,.48,.21);
    petal(p,5,1.02,1.51,.59,butter,white,-.22,.05,.19);
    ball(lift(p,1.08),.44,1.02,.44,pollen);break;}
  // Fans & ferns
  case 9:{
    const p=stalk(Y(1.32),.38,wood);
    fan(p,-1.36,1.36,11,3.33,.46,.07,sea,fern);
    fan(p,-1.35,1.35,9,2.63,.38,.53,jade,pea);
    basal(5,1.42,1.35,.39,sea,pea);break;}
  case 10:{
    const p=stalk(Y(2.63),.39,umber);
    for(let i=0;i<5;i++)frond(p,turn*i/5+.18,3.04,.05+.68*sin(i*5),1.34,5,1.23,i%2?sea:fern,i%2?jade:pea);
    tuft(p,5,.92,2.13,.33,pea,lime);break;}
  case 11:{
    for(let i=0;i<7;i++){
      const a=i*phi+.3;
      const p=curve(t=>R(a,1.42*t,(2.9-i*.28)*t-.2),4,.26,.24,ink);
      leaf(p,P(p,a,2.09,.49),1.15,.24,i%2?teal:jade,
        {arch:.78,fold:-.36,roll:.45*cos(a),bias:-.23,point:.58,scallop:.39,ribs:4,stripe:lime});
    }break;}
  case 12:{
    for(let i=0;i<3;i++){
      const a=.28+turn*i/3;
      const p=curve(t=>R(a,1.19*t,2.71*t-.2),4,.28,.21,sea);
      const at=t=>P(lift(p,1),a,1.09*(1+cos(PI+turn*t))*(1-.52*t),.99*sin(PI+turn*t)*(1-.52*t));
      curve(at,17,.27,.22,pea);rod(at(1),.34,acid);
      frond(R(a,.78,1.57),a,2.05,-.36,.79,4,1.02,jade,fern);
    }break;}
  // Small accents. Route stems along the lattice to keep a thin living core.
  case 13:{
    for(let i=-2;i<=2;i++){
      const x=i*.25,z=i%2*.25;
      shoot([[x,0,z],[x,.25,z],[x,.5+(i===0?.25:0),z]],s=>s>.72?lime:i%2?fern:pea,34,9);
    }
    shoot([[0,0,.25],[0,.25,.25],[0,.25,.5]],jade,31,9);break;}
  case 14:{
    for(const [x,z,h] of [[-.5,0,.5],[0,-.25,.75],[.5,.25,.5],[0,.5,.25]]){
      shoot([[x,0,z],[x,h,z]],fern,22,16);
      rod([x,h,z],.135,pollen);
      for(let j=0;j<4;j++)rod(P([x,h,z],j*PI/2,.25),.075,white);
    }break;}
  case 15:{
    for(let i=0;i<6;i++){
      const a=i*PI/3;
      shoot([R(a,.25,0),R(a,.25,.25),R(a,.49,.25),R(a,.73,.5)],s=>s>.51?ice:teal,35,9);
    }
    shoot([O,Y(.5)],jade);break;}
  case 16:{
    for(let i=-2;i<=2;i++){
      const x=i*.25,z=i%2*.25,h=i%2===0?.5:.75;
      shoot([[x,0,z],[x,h,z]],s=>s>.72?pink:berry,22,12);
      if(i%2===0)rod([x,h,z],.105,coral);
    }break;}
  // Wet margins
  case 17:{
    for(let i=-2;i<=2;i++){
      const x=i*.5,z=(i%2)*.5,h=2.5-(abs(i)*.5)+(i===1?.25:0);
      shoot([[x,0,z],[x,h,z]],moss,24,14);
      stem([x,h-.57,z],[x,h,z],.176,.15,bronze);
      shoot([[x,0,z],[x,.75,z],[x+Math.sign(i)*.25,.75,z],[x+Math.sign(i)*.25,1.25,z]],pea,27,9);
    }break;}
  case 18:{
    for(let i=0;i<6;i++){
      const a=i*phi+.3,h=1.82-.21*i;
      const p=R(a,1.13,h);
      stem(R(a,.28,-.21),p,.246,.24,jade);
      ball(p,.77,.21,.77,i%2?pea:fern);rod(lift(p,.18),.16,lime);
    }
    shoot([O,Y(2)],sea,31,19);
    petal(Y(1.95),5,.85,.51,.31,white,blush,.12);
    head(Y(2.17),.27,pollen,butter);break;}
  case 19:{
    for(const [x,z,h] of [[-.75,0,1.25],[0,-.25,2],[.75,.25,1.5]]){
      const p=[x,h,z];
      shoot([[x,0,z],p],ink,33,22);
      ball(p,.48,.7,.45,berry);
      for(let i=0;i<5;i++)leaf(p,P(p,turn*i/5,.64,.74),.28,.2,flame,{arch:-.15,tip:amber});
    }
    basal(5,1.66,.93,.43,jade,fern);break;}
  case 20:{
    for(let i=0;i<7;i++){
      const x=(i-3)*.39,z=.4*sin(7*i),a=[x,-.16,z],b=[x*1.27,.98+1.33*(1-abs(x)/1.2),z+.24*cos(i*3)];
      leaf(a,b,.33,.19,i%2?jade:teal,{arch:.25,tip:i%2?lime:pea,roll:.25});
    }break;}
  // Showpieces
  case 21:{
    basal(6,2.43,2.46,.54,sea,jade);
    const p=curve(t=>[-.39*t,2.54*t-.18,0],6,.26,.217,ink);
    leaf(P(p,PI,.42,-.1),P(p,0,2.49,.31),.48,.36,berry,{arch:-.13,tip:apricot,roll:.7,band:.74});
    for(let i=0;i<5;i++){
      const b=add(p,[.24*i,0,0]),a=-1+.45*i;
      leaf(b,P(b,.18,1.86*sin(a),1.95*cos(a)),.4,.21,i===4?indigo:flame,
        {bias:-.3,arch:.14,tip:i===4?sky:pollen,side:[0,0,1],roll:1.14});
    }break;}
  case 22:{
    const top=stalk(Y(4.22),.24,plum);
    for(let i=0;i<5;i++){
      const f=i/5;
      petal(Y(.62+i*.76),5,2.25-1.4*f,.56,.59-.2*f,[ink,sea,jade,fern,lime][i],[teal,jade,pea,lime,acid][i],-.21,i*1.19,.12);
    }rod(top,.39,acid);break;}
  case 23:{
    basal(6,2.43,2.45,.58,fern,pea);
    for(let j=0;j<3;j++){
      const a=.13+j*2.33,p=R(a,1.38,2.26-.52*j);
      curve(t=>P(O,a,t*1.38,(p[1]+.18)*t-.18),5,.27,.245,berry);
      ball(p,.65,.94,.63,berry);
      const hinge=P(p,-PI/2,.54,1.04);
      for(let i=0;i<9;i++){
        const b=i*turn/9;
        stem(p,P(p,b,.62,1.02),.3,.22,rust);
        rod(P(p,b,.62,1.02),.24,lemon);
      }
      leaf(hinge,P(hinge,PI/2,.99,.53),.66,.21,scarlet,{arch:.22,tip:flame});
    }break;}
  case 24:{
    const p=stalk(Y(2.12),.265,sea);
    for(let i=0;i<8;i++){
      const a=i*turn/8+.21;
      const to=add(p,[2.2*cos(a),2.25*sin(a)+.66,-.18]);
      leaf(p,to,.51,.23,i%2?violet:indigo,{arch:.12,side:[0,0,1],roll:1.45,tip:lilac,bias:.26});
    }
    head(P(p,PI/2,.3,.31),.61,amber,pollen);basal(7,2.07,1.61,.54,teal,sage);break;}
  // The forest's middle layer. More air between the side leaves.
  case 25:{
    const p=curve(t=>[-.6*t*t,5.41*t-.22,0],7,.38,.31,wood);
    roots(O,1.35,wood);
    for(let i=0;i<6;i++){
      const a=i*turn/6+.31;
      frond(p,a,3.91,-1.74+.49*sin(i*4),2.13,3,1.37,i%2?sea:fern,i%2?jade:pea);
    }
    tuft(p,5,1.48,2.12,.42,fern,lime);
    for(let i=0;i<4;i++)head(P(p,i*phi,.48,-.39),.44,rust,amber);break;}
  case 26:{
    roots(O,1.71,umber);
    const at=t=>[.57*sin(t*5),6.8*t-.21,0];
    curve(at,9,.57,.25,umber);
    for(let i=0;i<7;i++){
      const f=i/7,a=i*phi+.22,b=at(.29+.63*f);
      const tip=P(b,a,2.68-1.33*f,1.34);
      stem(b,tip,.278,.23,wood);
      petal(tip,5,1.72,.24,.72,sea,i%2?fern:jade,.36,.37*i);
      head(lift(tip,-.22),.43,scarlet,amber);
    }
    tuft(at(1),5,1.28,1.86,.39,pea,fern);break;}
  case 27:{
    const p=stalk(Y(5.62),.38,ink);
    for(let i=0;i<9;i++){
      const a=i*phi,l=3.6-.105*i;
      leaf(lift(p,-i*.19),P(p,a,l,.42-i*.33),.96,.27,i%2?teal:jade,
        {arch:1.08,fold:-.29,roll:.31*cos(i*4),scallop:.4,ribs:5,edge:fern,stripe:lime});
    }
    for(let i=0;i<4;i++)leaf(p,P(p,i*phi,1.56,2.67),.6,.25,pea,{arch:.28,tip:lime});
    pendant(P(p,.16,.6,-.64),2.65,.74,.1,berry,magenta,scarlet);break;}
  case 28:{
    roots(O,1.6,cinnamon);
    const at=s=>[.4*sin(s*5),s*6.35-.17,0];
    curve(at,10,.5,.31,cinnamon);
    for(let i=0;i<6;i++){
      const a=i*turn/6+.34,p=at(.63+.07*i);
      const b=curve(t=>P(p,a,t*(3-.11*i),1.51*t+.88*sin(PI*t)),6,.33,.24,wood);
      petal(b,6,1.57,-.61,.63,berry,i%2?rust:pink,.39,i);
      head(lift(b,.19),.42,scarlet,amber);
      if(i%2===0)pendant(b,2.75+.31*i,.19,a,berry,rust,amber);
    }break;}
  // Canopy and climbing plants
  case 29:{
    roots(O,2.62,wood,7);
    const at=t=>[.82*sin(t*5),t*10.2-.3,.42*t];
    curve(at,10,.79,.34,wood);
    for(let i=0;i<9;i++){
      const a=i*phi+.26,p=at(.46+.062*i),l=i===8?1.1:4.8-.31*i;
      const b=curve(t=>P(p,a,l*t,1.03*t+1.21*t*t),5,.45,.23,wood);
      for(let j=0;j<6;j++){
        const c=P(b,j*phi,1.06,.22*sin(j*3.4));
        ball(c,1.79,.83,1.55,i>5?fern:sea);
        ball(P(c,a,.16,.39),1.47,.72,1.31,i>5?pea:jade);
      }
      if(i%3===1)pendant(b,3.1+.19*i,.33,a,fern,pea,0);
    }break;}
  case 30:{
    const apex=stalk(Y(9.3),.54,umber);roots(O,1.65,umber);
    for(let i=0;i<5;i++){
      const p=Y(3.37+1.37*i);
      for(let j=0;j<7;j++){
        const a=j*turn/7+i*.58;
        const b=P(p,a,4.1-i*.59,-1.87+.26*i);
        leaf(p,b,1.05-i*.095,.39,i%2?sea:blue,{arch:1.22-i*.12,tip:teal,point:.62,scallop:.31,ribs:4});
      }
    }tuft(apex,7,1.24,2.33,.42,teal,ice);break;}
  case 31:{
    roots(O,2.52,wood,6);
    for(const side of [-1,1]){
      const fn=t=>[side*(.28+2.41*sin(t*PI)),t*9.7-.25,.38*sin(t*turn)];
      const b=curve(fn,12,.61,.4,wood);
      for(let i=0;i<4;i++){
        const a=i*phi+.51,p=fn(.63+i*.12);
        const q=P(p,a,2.35,.99);
        stem(p,q,.34,.27,cinnamon);
        tuft(q,9,2.44,1.63,.76,jade,pea,.38*i);
        if(i<2)pendant(q,4,.48,a,sea,jade,amber);
      }
      tuft(b,7,2.22,2.57,.55,fern,lime);
    }break;}
  case 32:{
    const at=t=>[1.79*t*t,9.1*t-.23,.56*sin(4*t)];
    const p=curve(at,10,.53,.28,bone);
    for(let i=0;i<8;i++){
      const a=i*turn/8+.29;
      frond(p,a,4.71,-1.71+1.11*sin(5*i),2.24,5,1.86,i%2?sea:fern,i%2?fern:pea);
    }
    const coil=t=>P(at(t),t*turn*2.1,.51);
    curve(coil,36,.245,.21,sea);
    for(let i=0;i<13;i++){
      const a=i/14*turn*2.1,b=coil(i/14);
      leaf(b,P(b,a,1.46,.34),.69,.22,jade,{arch:.22,fold:-.21,tip:pea,point:.56});
      if(i%3===2)rod(P(b,a,.42,.15),.4,flame);
    }
    tuft(p,5,1.51,2.81,.61,pea,lime);break;}
  }
}
const end=Number(process.argv[2]||32);
const data=[];
for(let id=1;id<=end;id++){
  start();study(id);const entry=save(id);data.push(entry);
  console.log(id,entry.span.join(' x '),'m',entry.total,'solid,',entry.removed,'unsupported samples removed');
}
fs.writeFileSync(path.join(out,'catalog.json'),JSON.stringify(data,null,2));

// Photograph the same bloom at the same grid pitch with no mesh scaling.
for (const n of [1,2,4,8,16]){
  start([0,0,0],1/n);study(5);
  console.log('Pink star 1/'+n,save(100+n));
}
start();
for(let k=0;k<8;k++)rod(Y(k*.25),.148,k%2===0?umber:white);
save(120);
// At 1/8 of the study size, doubling the sampling frequency doubles
// the count of cells across the same bloom. Use 25 cm / 2^k at read time.
for (let k=0;k<=4;k++){
  start([0,0,0],2**k/8);study(5);save(130+k);
}
