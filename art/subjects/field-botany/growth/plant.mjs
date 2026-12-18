// A compact organ graph. Coordinates are metres, y up. One tick is a
// presentation step, not a claim about the number of days a species takes.
export const add=([x,y,z],[a,b,c])=>[x+a,y+b,z+c];
export const scale=([x,y,z],k)=>[x*k,y*k,z*k];
export const mix=(p,q,t)=>add(scale(p,1-t),scale(q,t));
export const unit=p=>scale(p,1/(Math.hypot(...p)||1));
export const rad=(a,r,y=0)=>[r*Math.cos(a),y,r*Math.sin(a)];
export const up=h=>[0,h,0];
export const sat=x=>Math.min(1,Math.max(0,x));
export const ease=x=>sat(x)**2*(3-2*sat(x));
export const phi=2.39996323;
const {cos,sin,PI,max,min}=Math;
export const studies=[
  {id:'star',name:'Coral star',label:'Rosette',pitch:.05,frames:360,hold:32,rate:.018},
  {id:'vine',name:'Sunlace',label:'Climbing vine',pitch:.0625,frames:408,hold:30,rate:.021},
  {id:'tree',name:'Jade crown',label:'Canopy tree',pitch:.10,frames:456,hold:36,rate:.031},
  {id:'cut',name:'Jade crown',label:'After the cut',pitch:.10,frames:624,hold:42,rate:.031}
];
export const pole=y=>[.95+.095*sin(y*1.17),y,.19*cos(y*1.3)];
export function habitat(changes={}) {
  return {
    moisture:([x,y,z])=>sat(.72-.055*y+.19*sin(1.7*x+.55*z)),
    light:([x,y])=>sat(.76+.10*x+.035*y),
    clear:p=>p[1]>=0,
    warmth:1, support:pole, ...changes
  };
}

// The last segment can lengthen. All previous junctions stay in place.
// Lateral meristems are attached to a specific joint of a living axis.
class Axis {
  constructor(id,parent,joint,kind,dir,limit,speed,radius,angle=0){
    this.id=id;this.parent=parent;this.joint=joint;this.kind=kind;
    this.points=[parent?parent.points[joint]:[0,0,0]];
    this.direction=unit(dir);this.length=0;this.age=0;
    this.limit=limit;this.speed=speed;this.radius=radius;this.angle=angle;
    this.dormant=[];this.complete=false;this.scar=false;
  }
  get tip(){return this.points.at(-1);}
  get root(){return this.kind==='tap'||this.kind==='root'||this.kind==='feeder';}
}

export class Plant {
  constructor(spec,env=habitat()){
    this.spec=spec; this.env=env;
    this.woody=['tree','cut'].includes(spec.id);
    this.climber=spec.id==='vine';
    this.axes=[];this.leaves=[];this.events=[];this.leaders=[];
    this.water=0;this.reserve=.52;this.time=0;this.frame=0;this.nextId=0;
    this.event('Seed');
  }
  event(title){
    if(!this.events.some(e=>e.title===title))this.events.push({title,frame:this.frame});
  }
  axis(...args){
    const a=new Axis(this.nextId++,...args);
    this.axes.push(a);return a;
  }
  leaf(axis,index,angle,size,form='blade'){
    this.leaves.push({axis,index,angle,size,form,age:0});
  }
  get step(){return this.spec.pitch*2.2;}
  // Compare nearby candidate tips. Roots follow water, shoots favor light.
  // A support is a spatial query, so changing its position changes the path.
  heading(a){
    const {env}=this, p=a.tip, s=a.length/a.limit, theta=a.angle;
    let dir;
    switch(a.kind){
      case 'tap': dir=[.13*cos(11*s),-1,.085*sin(12*s)]; break;
      case 'root': dir=rad(theta+.21*sin(7*s+theta),1,-.17-.58*s+.13*cos(11*s));break;
      case 'feeder': dir=rad(theta,1,-.4-1.1*s);break;
      case 'stem':dir=[.11*sin(6*s),1,.08*cos(6*s)];break;
      case 'leader':dir=[.29*cos(6*s+.5),1,.14*sin(7*s)];break;
      case 'fork':dir=rad(theta,.21+1.1*(1-s)**4+.12*sin(7*s),1);break;
      case 'bough':dir=rad(theta+.18*sin(4*s),1,.21+1.0*s);break;
      case 'twig':dir=rad(theta,1,.7+.76*s);break;
      case 'vine':{
        const target=env.support?.(p[1]);
        if(!target || Math.hypot(target[0]-p[0],target[2]-p[2])>1.55){
          // Search as a low runner until a host comes into reach.
          dir=[.86,.11+.12*sin(a.length*4),.64*cos(a.length*3)];
          break;
        }
        const [dx,,dz]=add(p,scale(target,-1));
        const d=Math.hypot(dx,dz);
        if(d<.53 && !this.caught){
          this.caught=true;this.contactJoint=a.points.length-1;this.event('Support found');
        }
        if(!this.caught){dir=[-dx,.83,-dz];break;}
        const u=Math.atan2(dz,dx)+.32;
        const above=env.support(p[1]+.142);
        if(!above)return null;
        const next=add(above,rad(u,.42));
        const toward=unit(add(next,scale(p,-1)));
        return env.clear(add(p,scale(toward,this.step)))?toward:null;
      }
    }
    const choose=a.root?env.moisture:env.light;
    let best=-Infinity, candidate=null;
    for(const off of [0,-.22,.22]){
      const v=unit(add(unit(dir),[off,0,0]));
      const probe=add(p,scale(v,this.step));
      if(!a.root&&!env.clear(probe))continue;
      const score=choose(add(p,scale(v,.72)))-.18*Math.abs(off);
      if(score>best){candidate=v;best=score;}
    }
    return candidate?unit(mix(a.direction,candidate,.69)):null;
  }
  onJoint(a,i){
    const n=a.points.length-1, f=a.length/a.limit, t=n*phi+.17;
    const m=this.woody?3.6:this.climber?1.95:1.35;
    if(a.kind==='tap' && n<=9){
      this.axis(a,i,'root',rad(t,1,-.22),m*(1.12-.066*n),.41+.14*cos(t)**2,this.spec.pitch*(this.woody?1.66:1.22),t);
    } else if(a.kind==='root' && n%3===2 && f<.9){
      const b=t%2>1?1.18:-1.18;
      this.axis(a,i,'feeder',rad(a.angle+b,1,-.52),m*(.26+.09*sin(t)),.31,this.spec.pitch*.94,a.angle+b);
    } else if(a.kind==='vine' && n%4===1){
      const [x,,z]=a.tip, q=this.env.support?.(a.tip[1]);
      const angle=this.caught&&q?Math.atan2(z-q[2],x-q[0]):t;
      this.leaf(a,i,angle,.82+.14*cos(t),'heart');
    } else if(a.kind==='leader'||a.kind==='fork'){
      if(n>=3 && n%2===1)a.dormant.push(i);
      if(n%3===1&&f<.87)this.leaf(a,i,t,1.07,'young');
      const spacing=a.kind==='fork'?4:3;
      if(f>=.41 && n%spacing===0 && f<.98){
        this.event(this.wound?'New branches':'Branching');
        const angle=a.kind==='fork'?a.angle+1.4*sin(n*1.7):t;
        const length=(1.08-f)*4.4+(a.kind==='fork'?.64:1.17);
        this.axis(a,i,'bough',rad(angle,1,.23),length,.84,.27,angle);
      }
    } else if(a.kind==='bough'){
      if(n%3===1)this.leaf(a,i,t,.81,'young');
      if(n===3 || n===6){
        const angle=a.angle+(n===3?1.25:-1.18);
        this.axis(a,i,'twig',rad(angle,1,.46),a.limit*.48,.63,.16,angle);
      }
    }
  }
  extend(a,dt){
    a.age+=dt;
    if(a.complete){a.since+=dt;return;}
    let length=min(dt*a.speed,a.limit-a.length);
    while(length>1e-7){
      if(!a.remaining){
        const direction=this.heading(a);
        if(!direction)return;
        a.direction=direction;a.remaining=this.step;
        a.points.push(a.tip);
      }
      const d=min(length,a.remaining);
      a.points[a.points.length-1]=add(a.tip,scale(a.direction,d));
      a.remaining-=d;a.length+=d;length-=d;
      if(a.remaining<1e-7){
        a.remaining=0;this.onJoint(a,a.points.length-1);
      }
    }
    if(a.length>=a.limit-1e-6){
      a.complete=true;a.since=0;
      if(a.kind==='stem')this.event('Bud set');
      if(a.kind==='vine')this.event(this.caught?'Flower buds':'Search exhausted');
      if(a.kind==='bough')this.event(this.wound?'New canopy':'Crown forming');
    }
  }
  // Remove the distal subtree, including every organ supplied by it.
  // A surviving, rooted stump can spend stored reserves on actual new axes.
  cut(axis,index){
    if(!this.axes.includes(axis)||index<0||index>=axis.points.length-1)return false;
    const lost=new Set();
    for(const a of this.axes){
      if(lost.has(a.parent)||(a.parent===axis && a.joint>index))lost.add(a);
    }
    const kept=(a,i)=>!lost.has(a)&&(a!==axis||i<=index);
    this.axes=this.axes.filter(a=>!lost.has(a));
    this.leaves=this.leaves.filter(l=>kept(l.axis,l.index));
    this.leaders=this.leaders.filter(a=>a!==axis&&!lost.has(a));
    axis.points.length=index+1;axis.length=index*this.step;
    axis.scar=true;axis.complete=true;axis.since=0;
    axis.dormant=axis.dormant.filter(i=>i<index);
    this.wound={axis,at:this.time,responded:false};
    this.event('Trunk cut');
    return true;
  }
  recover(){
    const w=this.wound;
    if(!w || w.responded || this.time-w.at<.72 || this.reserve<.18)return;
    for(const [j,index] of w.axis.dormant.slice(-2).reverse().entries()){
      const angle=j===0?.15:PI+.23;
      const shoot=this.axis(w.axis,index,'fork',rad(angle,1.4,1),j===0?6.6:5.4,.92,.405,angle);
      this.leaders.push(shoot);
      this.reserve-=.08;
    }
    if(this.leaders.length)this.event('Bud release');
    w.responded=true;
  }
  tick(){
    const {spec,env}=this;
    const dt=spec.rate*sat(env.warmth);
    this.frame++;
    if(this.water<1){
      this.water=min(1,this.water+dt*env.moisture([0,0,0])/(spec.rate*21));
      if(this.water>=1){
        this.event('Germination');
        const m=this.woody?3.4:this.climber?2.1:1.34;
        this.tap=this.axis(null,0,'tap',up(-1),m,.93,spec.pitch*1.87);
      }
      return;
    }
    const roots=this.axes.filter(a=>a.root);
    const wet=roots.reduce((v,a)=>v+env.moisture(a.tip),0)/roots.length;
    let area=0;
    for(const l of this.leaves)area+=ease(l.age/.45)*env.light(l.axis.points[l.index]);
    // A deliberately small resource model. A seed can fund the first shoot
    // in darkness. Continued growth needs working foliage and wet roots.
    this.reserve=sat(this.reserve+dt*(min(.4,area*.13)-.135)*min(1,wet*2));
    const delta=dt*sat(wet/.63)*sat(this.reserve/.12);
    if(!delta)return;
    this.time+=delta;
    // An uninjured plant and its cut counterpart share the same early growth.
    if(this.woody && !this.wound && this.shoot?.length>1.42)this.event('Sapling');
    if(this.climber && this.caught && this.shoot.tip[1]>1.3)this.event('Climbing');
    if(this.shoot?.kind==='stem' && this.shoot.length>1.36)this.event('Flower stalk');
    if(!this.shoot && this.tap.length>spec.pitch*3){
      this.event('First leaves');
      const kind=this.woody?'leader':this.climber?'vine':'stem';
      const height=this.woody?8.45:this.climber?6.95:2.42;
      this.shoot=this.axis(this.tap,0,kind,up(1),height,this.woody?1.07:this.climber?1.2:1.08,this.woody?.54:this.climber?.108:.115);
      this.leaders.push(this.shoot);
      for(const angle of [.08,PI+.08])this.leaf(this.shoot,0,angle,.6,'seed');
    }
    if(this.shoot && !this.woody&&!this.climber){
      const n=this.leaves.length-2;
      if(n<7 && this.shoot.age>.14+n*.17){
        if(n===0)this.event('Rosette');
        this.leaf(this.shoot,0,n*phi+.1,1.82-.068*n,'basal');
      }
    }
    if(spec.id==='cut' && this.shoot?.length>=5.85 && !this.wound)this.cut(this.shoot,9);
    if(this.wound)this.recover();
    for(const a of this.axes.slice()){
      const pause=a.kind==='stem' && a.age<.56;
      this.extend(a,delta*(pause?.3:1));
    }
    for(const l of this.leaves)l.age+=delta;
    if(this.shoot?.kind==='stem' && this.shoot.since>.31)this.event('Petals opening');
    if(this.climber && this.caught && this.shoot?.since>.26)this.event('In flower');
    if(this.mature())this.event(this.wound?'Recovered crown':'Maturity');
  }
  mature(){
    if(this.climber&&!this.caught)return false;
    if(!this.leaders.length || !this.leaders.every(a=>a.complete))return false;
    if(!this.woody)return this.shoot.since>(this.climber?1.19:1.34);
    return this.axes.every(a=>a.root||a.scar||(a.complete&&a.since>.94));
  }
}
