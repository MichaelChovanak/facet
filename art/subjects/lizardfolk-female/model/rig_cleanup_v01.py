"""Rigid segmentation, scale plates and Facet contract rig; follows cleanup_v01.py."""
from collections import defaultdict
import bpy, bmesh, sys
from pathlib import Path
from mathutils import Vector
ROOT=Path(r'C:\Users\mchov\code\facet\art')
sys.path.insert(0,str(ROOT/'tools'))
import facet_blender as fb
scene=bpy.context.scene
OUT=ROOT/'subjects/lizardfolk-female/model'
base=bpy.data.objects['cleanup-working']
mats=list(base.data.materials)
# Each half-space is (normal, offset): keep dot(position, normal) >= offset.
def lower(z): return ((0,0,1),z)
def upper(z): return ((0,0,-1),-z)
regions={'head':[lower(.66)],'torso':[lower(.035),upper(.66),((-1,0,-.35),-.3875),((1,0,-.35),-.3875)],'pelvis':[lower(-.23),upper(.035),((1,0,0),-.31),((-1,0,0),-.31)]}
for side,sign in [('L',1),('R',-1)]:
    arm=((sign,0,.35),.3875)
    for name,lo,hi in [('upper_arm',.24,.57),('forearm',.005,.24),('hand',-.24,.005)]:
        regions[name+'.'+side]=[lower(lo),upper(hi),arm]
    for name,lo,hi in [('thigh',-.53,-.23),('shin',-.84,-.53),('foot',-1.1,-.84)]:
        regions[name+'.'+side]=[lower(lo),upper(hi),((sign,0,0),0),((0,-1,0),-.205)]
for name,lo,hi in [('tail',-.4,.36),('tail.001',.36,.60),('tail.002',.60,1.0)]:
    regions[name]=[upper(-.23),((0,1,0),.205),((1,0,0),lo),((-1,0,0),-hi)]
parts={}
for name,planes in regions.items():
    bm=bmesh.new(); bm.from_mesh(base.data)
    for normal,offset in planes:
        n=Vector(normal); point=n*(offset/n.length_squared)
        bmesh.ops.bisect_plane(bm,geom=list(bm.verts)+list(bm.edges)+list(bm.faces),dist=.000001,plane_co=point,plane_no=n,clear_inner=True,clear_outer=False)
        edges=[e for e in bm.edges if e.is_boundary]
        filled=bmesh.ops.holes_fill(bm,edges=edges,sides=0)
        for f in filled.get('faces',[]): f.material_index=0
        bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces))
    bmesh.ops.remove_doubles(bm,verts=list(bm.verts),dist=.00001)
    bmesh.ops.triangulate(bm,faces=list(bm.faces))
    me=bpy.data.meshes.new(name+'-geometry');bm.to_mesh(me);bm.free();me.update()
    for m in mats: me.materials.append(m)
    ob=bpy.data.objects.new(name+'-mesh',me);scene.collection.objects.link(ob);parts[name]=ob
bpy.data.objects.remove(base,do_unlink=True)

def merge_into(ob,target):
    bpy.ops.object.select_all(action='DESELECT'); target.select_set(True); ob.select_set(True)
    bpy.context.view_layer.objects.active=target; bpy.ops.object.join()

def keep_main_surface(ob):
    bm=bmesh.new();bm.from_mesh(ob.data);seen=set();islands=[]
    for v in bm.verts:
        if v in seen: continue
        todo=[v];seen.add(v);g=[]
        while todo:
            w=todo.pop();g.append(w)
            for e in w.link_edges:
                n=e.other_vert(w)
                if n not in seen:seen.add(n);todo.append(n)
        islands.append(g)
    main=max(islands,key=len)
    bmesh.ops.delete(bm,geom=[v for g in islands if g is not main for v in g],context='VERTS')
    bm.to_mesh(ob.data);bm.free();ob.data.update()

for ob in parts.values(): keep_main_surface(ob)

# Low overlapping scale shields: buried bases, not dangling feather strands.
# Cast onto each owning body's back; preserve attachment when joints turn.
scale_records=[]
for owner,rows in [('head',[(.76,.08),(.84,.08),(.91,.055)]),('torso',[(.55,.06),(.62,.05)])]:
    ob=parts[owner]
    for z,span in rows:
        for x in [-span,0,span]:
            hit,loc,n,idx=ob.ray_cast(Vector((x,.8,z)),Vector((0,-1,0)))
            if not hit: continue
            w=.043; h=.085; y=loc.y
            verts=[(x-w,y-.024,z+.025),(x+w,y-.024,z+.025),(x+w*.75,y-.022,z-.025),(x,y-.02,z-h),(x-w*.75,y-.022,z-.025),(x,y+.027,z-.012)]
            faces=[(0,4,3,2,1),(0,1,5),(1,2,5),(2,3,5),(3,4,5),(4,0,5)]
            me=bpy.data.meshes.new('rooted-scale'); me.from_pydata(verts,[],faces); me.materials.append(mats[0]); me.update()
            sc=bpy.data.objects.new('rooted-scale',me); scene.collection.objects.link(sc)
            # Exact boolean makes the scale and skin one connected surface.
            bpy.context.view_layer.objects.active=ob
            mod=ob.modifiers.new('Fuse rooted scale','BOOLEAN'); mod.operation='UNION'; mod.solver='EXACT'; mod.object=sc
            bpy.ops.object.modifier_apply(modifier=mod.name)
            bpy.data.objects.remove(sc,do_unlink=True)
            scale_records.append({'part':owner,'root':[x,y,z],'burial':.02})

for owner in ['head','torso']: keep_main_surface(parts[owner])

# Add inserts after skin unions. Socket positions follow the asymmetric source.
head=parts['head']
for side,x in [('L',.158),('R',-.025)]:
    hit,loc,n,idx=head.ray_cast(Vector((x,-1,.82)),Vector((0,1,0)))
    if hit:
        n.z=0; n.normalize()
        turn=n.to_track_quat('-Y','Z').to_matrix()
        for name,radii,offset,mat in [('eye',(.050,.020,.038),.002,mats[5]),('pupil',(.014,.009,.025),.020,mats[4])]:
            c=loc+n*offset
            eye=fb.blob(name+'.'+side,c,radii,mat,jitter=0)
            for v in eye.data.vertices: v.co=c+turn@(v.co-c)
            merge_into(eye,head)

# Reassign clothing at anatomical boundaries, keeping bare limbs green.
for name,ob in parts.items():
    for p in ob.data.polygons:
        x,y,z=p.center; a=abs(x)
        if name.startswith('upper_arm'): p.material_index=2 if z>.45 else 0
        if name.startswith('hand'): p.material_index=0
        if name.startswith('thigh'):
            p.material_index=3 if z>-.39 and (y<-.20 or y>.15 or (a<.11 and y<-.10)) else 0
        if name=='pelvis': p.material_index=2 if z>-.10 else 3
        if name=='torso' and .14<z<.48 and a<.27 and y<-.16:
            p.material_index=2 if abs(z-(.35-x))<.027 or abs(z-(.30+x))<.020 else 3

bones=[('pelvis',(0,0,-.15),(0,0,.035),None),('torso',(0,0,.035),(0,0,.54),'pelvis'),('head',(0,0,.66),(0,0,.86),'torso')]
def section_center(name,z,tolerance=.003):
    vs=[v.co for v in parts[name].data.vertices if abs(v.co.z-z)<tolerance]
    return ((min(v.x for v in vs)+max(v.x for v in vs))/2,(min(v.y for v in vs)+max(v.y for v in vs))/2,z)
for side,s in [('L',1),('R',-1)]:
    shoulder=section_center('upper_arm.'+side,.47,.025); elbow=section_center('forearm.'+side,.24); wrist=section_center('hand.'+side,.005)
    hip=section_center('thigh.'+side,-.23); knee=section_center('shin.'+side,-.53); ankle=section_center('foot.'+side,-.84)
    bones += [('upper_arm.'+side,shoulder,elbow,'torso'),('forearm.'+side,elbow,wrist,'upper_arm.'+side),('hand.'+side,wrist,(s*.60,-.09,-.16),'forearm.'+side),('thigh.'+side,hip,knee,'pelvis'),('shin.'+side,knee,ankle,'thigh.'+side),('foot.'+side,ankle,(s*.23,-.18,-.95),'shin.'+side)]
bones += [('tail',(.12,.25,-.24),(.36,.34,-.40),'pelvis'),('tail.001',(.36,.34,-.40),(.60,.40,-.58),'tail'),('tail.002',(.60,.40,-.58),(.60,.40,-.76),'tail.001')]
# Small buried joint volumes keep capped rigid segments overlapping as they turn.
for name,h,t,parent in bones:
    if name.startswith(('upper_arm','forearm','hand','thigh','shin','foot')):
        radius=.047 if name.startswith(('upper_arm','forearm','shin')) else .029 if name.startswith(('hand','foot')) else .070
        joint=fb.blob('joint-overlap',h,(radius,radius,radius),mats[0],jitter=0)
        merge_into(joint,parts[name])

# The contract asks for arms hanging in the rest pose, not the source A-pose.
from mathutils import Matrix
for side,sign in [('L',1),('R',-1)]:
    pivot=Vector(next(h for n,h,t,p in bones if n=='upper_arm.'+side));turn=Matrix.Rotation(sign*.36,3,'Y')
    names=['upper_arm.'+side,'forearm.'+side,'hand.'+side]
    for name in names:
        for v in parts[name].data.vertices: v.co=pivot+turn@(v.co-pivot)
    bones=[(n,tuple(pivot+turn@(Vector(h)-pivot)),tuple(pivot+turn@(Vector(t)-pivot)),p) if n in names else (n,h,t,p) for n,h,t,p in bones]
# Scale and ground consistently before creating pivots.
S=.91
ground=min(v.co.z for o in parts.values() for v in o.data.vertices)
def delivery(v): return (v[0]*S,v[1]*S,(v[2]-ground)*S)
for o in parts.values():
    for v in o.data.vertices: v.co=delivery(v.co)
    bm=bmesh.new(); bm.from_mesh(o.data); bmesh.ops.triangulate(bm,faces=list(bm.faces)); bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces)); bm.to_mesh(o.data); bm.free()
    for p in o.data.polygons: p.use_smooth=False
    for uv in list(o.data.uv_layers): o.data.uv_layers.remove(uv)
rig=fb.armature('FemaleLizardfolk_RIG',[(n,delivery(h),delivery(t),p) for n,h,t,p in bones])
for name,o in parts.items(): fb.attach(o,rig,name)
rig.show_in_front=True
scene['source']='Hunyuan female geometry v01; preserved original'
scene['scale_attachment']='15 low shields, roots buried 20 mm and boolean union to their rigid owner'
print('triangles',fb.triangles(),'bones',len(rig.data.bones),'scales',len(scale_records))
