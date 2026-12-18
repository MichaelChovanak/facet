import test from 'node:test';
import assert from 'node:assert/strict';
import {Plant,habitat,studies,sat} from './plant.mjs';
import {sample,colors} from './organs.mjs';
import {Field} from './field.mjs';

function grow(id,changes={},ticks){
  const spec=studies.find(s=>s.id===id);
  const plant=new Plant(spec,habitat(changes));
  for(let n=0;n<(ticks??spec.frames-spec.hold);n++)plant.tick();
  return plant;
}

for(const spec of studies){
  test(spec.id+' germinates, forms attached organs and reaches maturity',()=>{
    const p=grow(spec.id);
    assert(p.mature());
    assert(p.events.find(e=>e.title==='Germination').frame<p.events.find(e=>e.title==='First leaves').frame);
    assert(p.axes.some(a=>a.kind==='feeder'));
    assert.equal(new Set(p.axes.map(a=>a.id)).size,p.axes.length);
    for(const a of p.axes){
      if(!a.parent)continue;
      assert(p.axes.includes(a.parent));
      assert.equal(a.points[0],a.parent.points[a.joint]);
    }
    for(const l of p.leaves)assert(p.axes.includes(l.axis)&&l.axis.points[l.index]);
    const field=new Field(spec.pitch);
    sample(p,field);
    let triangles=0,min=Infinity,max=-Infinity;
    field.triangles((a,b,c,m)=>{
      assert(colors[m]);
      for(const point of [a,b,c]){
        assert(point.every(Number.isFinite));
        min=Math.min(min,point[1]);max=Math.max(max,point[1]);
      }
      triangles++;
    });
    assert(triangles>100 && min<0 && max>0);
  });
}

test('the two trees have the same history until the cut',()=>{
  const control=grow('tree',{},218),cut=grow('cut',{},218);
  assert.deepEqual(cut.axes,control.axes);
  const trunk=cut.shoot,roots=cut.axes.filter(a=>a.root);
  const removed=cut.axes.filter(a=>a.parent===trunk&&a.joint>9);
  assert(removed.length);
  cut.tick();
  assert.equal(trunk.scar,true);
  assert.equal(cut.leaders.length,0);
  assert(removed.every(a=>!cut.axes.includes(a)));
  assert(roots.every(a=>cut.axes.includes(a)));
  assert.equal(trunk.points.length,10);
  while(cut.frame<582)cut.tick();
  assert.equal(cut.leaders.length,2);
  assert(cut.leaders.every(a=>a.parent===trunk&&a.joint<9));
  assert(cut.leaders[0].tip[0]>1 && cut.leaders[1].tip[0]<-1);
});

test('cutting below the viable buds leaves no replacement leader',()=>{
  const p=grow('tree',{},210);
  assert(p.cut(p.shoot,1));
  for(let i=0;i<180;i++)p.tick();
  assert.equal(p.leaders.length,0);
  assert(!p.mature());
});

test('dry seeds wait, drought slows growth, darkness exhausts the seed reserve',()=>{
  const seed=grow('tree',{moisture:()=>0});
  assert.equal(seed.axes.length,0);
  seed.env=habitat();for(let i=0;i<45;i++)seed.tick();
  assert(seed.shoot);
  const dry=grow('tree',{moisture:()=>.35}),dark=grow('tree',{light:()=>0});
  assert(dry.shoot.length>0 && dry.shoot.length<grow('tree').shoot.length);
  assert.equal(dark.reserve,0);
  assert(!dark.mature());
  assert.equal(grow('tree',{warmth:0}).axes.length,0);
});

test('local moisture and light gradients steer different growing tips',()=>{
  const left=grow('tree',{light:([x])=>sat(.63-.41*x)});
  const right=grow('tree',{light:([x])=>sat(.63+.41*x)});
  assert(right.shoot.tip[0]-left.shoot.tip[0]>1);
  assert.deepEqual(left.tap.tip,right.tap.tip);
  const west=grow('tree',{moisture:([x])=>sat(.67-.39*x)});
  const east=grow('tree',{moisture:([x])=>sat(.67+.39*x)});
  assert(east.tap.tip[0]-west.tap.tip[0]>1);
  assert(grow('tree',{clear:([,y])=>y<1.4}).shoot.tip[1]<1.4);
});

test('the vine needs a reachable host to climb and bloom',()=>{
  const runner=grow('vine',{support:null}),climber=grow('vine');
  assert(!runner.caught&&!runner.mature());
  assert(!runner.events.some(e=>e.title==='Flower buds'));
  assert(runner.shoot.tip[1]<1.5);
  assert(climber.caught&&climber.shoot.tip[1]>4.5);
});
