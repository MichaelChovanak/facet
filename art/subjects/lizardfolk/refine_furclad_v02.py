"""Refine the open v01 study, keeping its saved .blend intact."""
import bpy, math, random, ast, os
from mathutils import Vector
random.seed(42)
OUT='C:/Users/mchov/code/facet/art/subjects/lizardfolk'
path=OUT+'/lizardfolk_furclad_v02.blend'
if os.path.exists(path): raise RuntimeError('v02 already exists; choose a new version')
scene=bpy.context.scene
root=bpy.data.objects['Lizardfolk_Furclad_v01']
# Reuse only mesh-building functions, never the scene-creation statements.
tree=ast.parse(open(OUT+'/build_furclad_v01.py',encoding='utf-8').read())
defs=ast.Module(body=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in ['mesh','tube','ellipsoid']],type_ignores=[])
exec(compile(defs,'mesh_helpers','exec'))
mats={n:[bpy.data.materials[n+k] for k in ['0.96','1','1.04']] for n in ['skin','ridge','ivory','fur','hide','dark','gold']}
def remove_prefixes(prefixes):
    for ob in list(root.children):
        if any(ob.name.startswith(p) for p in prefixes): bpy.data.objects.remove(ob,do_unlink=True)
def panel(name,base,tip,width,normal,mat='fur',ridge=.025,thickness=.008):
    b,t,n=Vector(base),Vector(tip),Vector(normal).normalized(); d=t-b; u=d.cross(n).normalized()*width*.5
    # Broad roots disappear under the preceding layer; a central keel catches light.
    edge=[b-u*.76,b+u*.76,b+d*.31+u,b+d*.67+u*.72,t,b+d*.67-u*.72,b+d*.31-u]
    vs=[tuple(p) for p in edge]+[tuple(b+d*.38+n*ridge)]+[tuple(p-n*thickness) for p in edge]
    fs=[(i,(i+1)%7,7) for i in range(7)]
    fs+=[(i,8+i,8+(i+1)%7,(i+1)%7) for i in range(7)]+[tuple(8+i for i in reversed(range(7)))]
    return mesh(name,vs,fs,mat)

# Mantle: coherent two-tier shoulder wrap instead of scattered narrow leaves.
remove_prefixes(['Mantle_'])
for tier in [1,0]:
    count=18 if tier else 16
    for j in range(count):
        a=2*math.pi*(j+.43*tier)/count; front=-math.sin(a); side=abs(math.cos(a))
        if front>.95: continue
        rx=.205 if tier else .125; ry=.14 if tier else .095
        tx=.39 if tier else .32; ty=.245 if tier else .205
        z=1.48 if tier else 1.56
        endz=(1.22 if tier else 1.34)+.055*side+random.uniform(-.018,.018)
        panel('Mantle_%d_%02d'%(tier,j),(rx*math.cos(a),ry*math.sin(a),z),
              (tx*math.cos(a),ty*math.sin(a),endz),.17 if tier else .145,
              (math.cos(a),math.sin(a),.35),'fur',.022)
# Uppermost short ruff conceals roots around the neck.
for j in range(12):
    a=2*math.pi*(j+.1)/12
    if -math.sin(a)>.92: continue
    panel('Mantle_ruff_%02d'%j,(.105*math.cos(a),.09*math.sin(a),1.555),(.21*math.cos(a),.16*math.sin(a),1.47),.115,(math.cos(a),math.sin(a),.5),'fur',.016)

# Long overlapping hide flaps, with generous roots under the belt.
remove_prefixes(['Hide_skirt','Front_loin','Front_overlap','Diamond_belt'])
for j in range(10):
    a=2*math.pi*(j+.5)/10
    if math.sin(a)>.9: continue
    panel('Hide_lower_%02d'%j,(.175*math.cos(a),.13*math.sin(a),1.04),(.285*math.cos(a),.205*math.sin(a),.66+random.uniform(-.03,.02)),.20,(math.cos(a),math.sin(a),0),'hide',.012)
for j in range(10):
    a=2*math.pi*j/10
    if math.sin(a)>.9: continue
    panel('Hide_upper_%02d'%j,(.19*math.cos(a),.15*math.sin(a),1.025),(.275*math.cos(a),.22*math.sin(a),.79+random.uniform(-.02,.02)),.19,(math.cos(a),math.sin(a),0),'fur',.012)
panel('Loincloth_lower',(0,-.168,1.035),(0,-.243,.64),.285,(0,-1,0),'hide',.014)
panel('Loincloth_upper',(0,-.190,1.025),(0,-.257,.78),.255,(0,-1,0),'hide',.012)
mesh('Diamond_buckle',[(-.07,-.171,1.057),(0,-.174,1.117),(.07,-.171,1.057),(0,-.18,.997),(0,-.201,1.057)],[(0,1,4),(1,2,4),(2,3,4),(3,0,4)],'gold')

# More anatomical muscle profiles: shoulder, biceps, elbow, forearm, thigh and calf.
remove_prefixes(['R_arm','L_arm','L_thigh','R_thigh','L_calf','R_calf','L_knee','R_knee'])
arm_paths={'R':[(.27,0,1.42),(.30,-.002,1.365),(.335,-.014,1.285),(.365,-.025,1.20),(.385,-.028,1.13),(.414,-.052,1.045),(.435,-.078,.94),(.44,-.085,.87)],
           'L':[(-.27,0,1.42),(-.30,-.005,1.36),(-.33,-.025,1.28),(-.36,-.05,1.21),(-.38,-.06,1.16),(-.425,-.125,1.145),(-.48,-.215,1.15),(-.52,-.26,1.16)]}
for side,pts in arm_paths.items():
    ob=tube(side+'_arm_sculpt',pts,[(.075,.075),(.108,.099),(.093,.105),(.076,.084),(.060,.063),(.078,.071),(.057,.055),(.046,.044)],n=10)
    for v in ob.data.vertices:
        v.co+=Vector((random.uniform(-.0015,.0015),random.uniform(-.0015,.0015),random.uniform(-.0015,.0015)))
for s,side in [(-1,'L'),(1,'R')]:
    tube(side+'_thigh_sculpt',[(s*.135,.015,.89),(s*.16,.00,.81),(s*.18,-.02,.71),(s*.19,-.04,.60),(s*.19,-.045,.51)],[(.105,.115),(.125,.13),(.115,.12),(.083,.085),(.070,.075)],n=10)
    tube(side+'_calf_sculpt',[(s*.19,-.045,.53),(s*.195,-.01,.47),(s*.21,.025,.39),(s*.23,.045,.28),(s*.235,.035,.19),(s*.235,.02,.105)],[(.068,.075),(.074,.075),(.092,.093),(.068,.07),(.044,.05),(.048,.046)],n=9)

# Shorten and broaden the rear skull; lower the bridge so the face reads reptilian.
for name in ['Skull','Long_upper_muzzle']:
    ob=bpy.data.objects[name]
    for v in ob.data.vertices:
        if v.co.z>1.79: v.co.z=1.79+(v.co.z-1.79)*.73
        if name=='Skull': v.co.x*=1.06
# Eyes sit on angled cheek planes, visible from both front and side.
remove_prefixes(['L_eye','R_eye','L_amber','R_amber','L_slit','R_slit','L_brow','R_brow','L_cheek','R_cheek','Neck_crest'])
for s,side in [(-1,'L'),(1,'R')]:
    normal=Vector((s*.82,-.57,.04)).normalized(); c=Vector((s*.121,-.112,1.802))
    tangent=Vector((s*.57,.82,0)); up=Vector((0,0,1))
    def eye_patch(name,center,w,h,mat,bulge):
        vs=[tuple(center+tangent*(math.cos(2*math.pi*j/8)*w)+up*(math.sin(2*math.pi*j/8)*h)) for j in range(8)]
        vs.append(tuple(center+normal*bulge))
        return mesh(name,vs,[(j,(j+1)%8,8) for j in range(8)],mat)
    eye_patch(side+'_socket',c,.039,.024,'ridge',.008)
    eye_patch(side+'_eye',c+normal*.009,.025,.015,'gold',.005)
    eye_patch(side+'_pupil',c+normal*.015,.0045,.013,'dark',.002)
    mesh(side+'_angular_brow',[(s*.079,-.163,1.821),(s*.147,-.139,1.829),(s*.152,-.071,1.847),(s*.10,-.019,1.844),(s*.109,-.11,1.859)],[(0,1,4),(1,2,4),(2,3,4),(3,0,4),(3,2,1,0)],'skin')
    panel(side+'_cheek_plate',(s*.111,-.045,1.803),(s*.178,.069,1.754),.10,(s,0,.1),'skin',.019)
    panel(side+'_rear_cheek',(s*.097,.048,1.773),(s*.13,.155,1.70),.085,(s,0,.1),'ridge',.015)
for i,(y,z) in enumerate([(.087,1.79),(.101,1.70),(.10,1.61)]):
    panel('Nape_crest_%d'%i,(0,y,z+.048),(0,y+.10,z-.035),.095,(1,0,0),'ridge',.025)

# Sculpt the open hand as three curled digits plus a separate green thumb and ivory claw.
remove_prefixes(['R_finger','R_talon','R_thumb'])
for j in range(3):
    x=.405+j*.043; dz=.012*abs(j-1)
    tube('R_digit_%d'%j,[(x,-.103,.806),(x+.014,-.108,.765+dz),(x+.018,-.145,.727+dz),(x+.009,-.17,.722+dz)],[.023,.023,.019,.014],n=7)
    tube('R_claw_%d'%j,[(x+.009,-.169,.727+dz),(x+.002,-.198,.699+dz),(x-.016,-.208,.697+dz)],[.017,.011,.001],'ivory',7)
tube('R_thumb_green',[(.397,-.078,.849),(.363,-.10,.820),(.35,-.137,.79)],[.027,.025,.020],n=7)
tube('R_thumb_claw',[(.35,-.137,.798),(.352,-.165,.77),(.368,-.18,.763)],[.019,.012,.001],'ivory',7)
# Lower and widen the dorsal scutes; the reference has an integrated ridge, not thin spikes.
remove_prefixes(['Tail_dorsal'])
for i,(y,z,x,r) in enumerate([(.27,.78,0,.12),(.44,.60,.015,.105),(.64,.40,.045,.082),(.84,.25,.102,.055),(1.01,.19,.21,.032)]):
    vs=[(x-r*.45,y-.06,z+r*.70),(x+r*.45,y-.06,z+r*.70),(x+r*.30,y+.08,z+r*.65),(x-r*.30,y+.08,z+r*.65),(x,y+.025,z+r+.045)]
    mesh('Tail_scute_%d'%i,vs,[(0,1,4),(1,2,4),(2,3,4),(3,0,4),(3,2,1,0)],'ridge')

# Correct outward normals on all new closed meshes, preserving flat shading.
import bmesh
for ob in root.children:
    if ob.type=='MESH':
        bm=bmesh.new(); bm.from_mesh(ob.data); bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces)); bm.to_mesh(ob.data); bm.free()
# Final fit corrections established from rendered front/side/back inspection.
for ob in root.children:
    if ob.name.startswith('Mantle_'):
        for v in ob.data.vertices:
            x,y,z=v.co
            side=abs(x)/max(.001,math.sqrt(x*x+y*y))
            v.co.z+=.12*math.exp(-((abs(x)-.28)/.15)**2)*side
            v.co.x*=1.16
            if y<0: v.co.y=y*1.28-.018
        c=sum((v.co for v in ob.data.vertices),Vector())/len(ob.data.vertices)
        for v in ob.data.vertices:
            if c.y<-.1 and abs(c.x)<.13: v.co.x+=(.065 if c.x>0 else -.065)
            if v.co.z>1.55: v.co.z=1.55+(v.co.z-1.55)*.2
    if ob.name.startswith('Belly_scute_') and int(ob.name.rsplit('_',1)[1])>=4:
        for v in ob.data.vertices: v.co.x*=.82
root.name='Lizardfolk_Furclad_v02'; scene.name='Lizardfolk • Furclad reference v02'
scene['status']='Refined static mesh study v02; no rig'
scene.render.filepath=OUT+'/lizardfolk_blender-study_v05.png'
bpy.ops.wm.save_as_mainfile(filepath=path)
bpy.ops.render.render(write_still=True)
print('Saved refined v02 model; parts',len(root.children))
