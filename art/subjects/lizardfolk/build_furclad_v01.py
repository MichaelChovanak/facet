import bpy, math, random, os
from mathutils import Vector
random.seed(18)
OUT = 'C:/Users/mchov/code/facet/art/subjects/lizardfolk'
scene = bpy.data.scenes.new('Lizardfolk • Furclad reference v01')
bpy.context.window.scene = scene
root = bpy.data.objects.new('Lizardfolk_Furclad_v01', None)
scene.collection.objects.link(root)
mats = {}
def material(name, hx):
    c = [int(hx[i:i+2],16)/255 for i in (0,2,4)]
    c = [v/12.92 if v<=0.04045 else ((v+0.055)/1.055)**2.4 for v in c]
    group=[]
    for k in (0.96,1,1.04):
        m=bpy.data.materials.new(name+str(k)); m.diffuse_color=(*[v*k for v in c],1); m.use_nodes=True
        bs=next(n for n in m.node_tree.nodes if n.type=='BSDF_PRINCIPLED')
        bs.inputs['Base Color'].default_value=m.diffuse_color; bs.inputs['Roughness'].default_value=1
        group.append(m)
    mats[name]=group
for name,h in [('skin','3D754D'),('ridge','315E40'),('ivory','D9C9A0'),('fur','A38761'),('hide','75573D'),('dark','42484B'),('gold','C18A45')]: material(name,h)
def mesh(name,verts,faces,mat):
    me=bpy.data.meshes.new(name); me.from_pydata(verts,[],faces); me.update()
    ob=bpy.data.objects.new(name,me); scene.collection.objects.link(ob); ob.parent=root
    for m in mats[mat]: me.materials.append(m)
    for p in me.polygons: p.material_index=random.choices([0,1,2],[1,5,1])[0]; p.use_smooth=False
    return ob
def tube(name,points,radii,mat='skin',n=10):
    pts=[Vector(p) for p in points]; vs=[]
    for i,p in enumerate(pts):
        d=(pts[min(i+1,len(pts)-1)]-pts[max(i-1,0)]).normalized()
        u=Vector((1,0,0)); u=(u-d*u.dot(d)).normalized(); v=d.cross(u).normalized()
        a,b=radii[i] if isinstance(radii[i],tuple) else (radii[i],radii[i])
        for j in range(n):
            t=2*math.pi*j/n; vs.append(tuple(p+u*(a*math.cos(t))+v*(b*math.sin(t))))
    fs=[tuple(reversed(range(n)))]
    for i in range(len(pts)-1):
        for j in range(n):
            a=i*n+j; b=i*n+(j+1)%n; c=b+n; d=a+n
            fs.extend([(a,b,d),(b,c,d)] if (i+j)%2 else [(a,b,c),(a,c,d)])
    fs.append(tuple((len(pts)-1)*n+j for j in range(n)))
    return mesh(name,vs,fs,mat)
def leaf(name,base,tip,width,normal,mat='fur',thick=0.025):
    b=Vector(base); t=Vector(tip); n=Vector(normal).normalized(); d=t-b; u=d.cross(n).normalized()*width/2
    outline=[b-u*.55,b+u*.55,b+d*.36+u,b+d*.72+u*.60,t,b+d*.72-u*.60,b+d*.36-u]
    vs=[tuple(p) for p in outline]+[tuple(b+d*.42+n*thick)]
    fs=[(i,(i+1)%7,7) for i in range(7)]+[tuple(reversed(range(7)))]
    return mesh(name,vs,fs,mat)
def ellipsoid(name,loc,scale,mat='skin'):
    bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2,radius=1,location=loc)
    ob=bpy.context.object; ob.name=name; ob.scale=scale; ob.parent=root
    for m in mats[mat]: ob.data.materials.append(m)
    for p in ob.data.polygons: p.material_index=random.choices([0,1,2],[1,6,1])[0]
    return ob
# The chest, waist and pelvis are a designed continuous surface.
tube('Body_contoured',[(0,0,z) for z in [.79,.9,1.03,1.15,1.31,1.44,1.50]],[(.16,.105),(.205,.14),(.17,.12),(.18,.125),(.245,.15),(.275,.135),(.19,.11)],n=12)
tube('Neck',[(0,.015,1.43),(0,.015,1.58),(0,-.02,1.72)],[(.13,.105),(.105,.09),(.10,.085)],n=10)
for i,(z,w,y) in enumerate([(1.08,.14,-.126),(1.17,.155,-.135),(1.26,.18,-.147),(1.35,.19,-.146),(1.44,.15,-.13),(1.53,.092,-.096),(1.62,.08,-.095)]):
    leaf('Belly_scute_%02d'%i,(0,y,z+.065),(0,y-.006,z-.047),w*2,(0,-1,0),'ivory',.017)
# Legs have distinct thigh, kneecap, calf and narrow heel profiles.
for s,side in [(-1,'L'),(1,'R')]:
    tube(side+'_thigh',[(s*.14,0,.88),(s*.175,-.015,.76),(s*.19,-.035,.61),(s*.19,-.045,.51)],[(.12,.13),(.13,.13),(.102,.102),(.077,.075)],n=10)
    ellipsoid(side+'_knee',(s*.19,-.055,.51),(.082,.09,.095))
    tube(side+'_calf',[(s*.19,-.025,.51),(s*.21,.02,.40),(s*.23,.055,.27),(s*.235,.02,.12)],[(.073,.075),(.09,.09),(.063,.07),(.05,.05)],n=9)
    tube(side+'_foot',[(s*.235,.055,.09),(s*.235,-.06,.07),(s*.235,-.15,.055)],[(.06,.065),(.10,.06),(.105,.035)],n=8)
    for j in range(3):
        x=s*.235+(j-1)*.075
        tube(side+'_toe_'+str(j),[(x,-.105,.07),(x,-.18,.055),(x,-.22,.035)],[(.037,.038),(.035,.033),(.024,.02)],n=7)
        tube(side+'_claw_'+str(j),[(x,-.195,.059),(x,-.245,.046),(x,-.278,.016)],[.026,.020,.001],'ivory',6)
# Relaxed right claw; left elbow bent to grip the spear.
arms={'R':[(.27,0,1.40),(.34,-.005,1.28),(.385,-.025,1.13),(.43,-.07,.99),(.44,-.085,.87)],'L':[(-.27,0,1.40),(-.33,-.015,1.29),(-.38,-.06,1.16),(-.46,-.19,1.14),(-.52,-.26,1.16)]}
for side,ps in arms.items():
    tube(side+'_arm',ps,[(.105,.10),(.105,.095),(.072,.07),(.075,.07),(.048,.045)],n=10)
    a,b=Vector(ps[2]),Vector(ps[4]); d=b-a
    tube(side+'_leather_bracer',[a+d*.23,a+d*.38,a+d*.84,a+d*.95],[.087,.092,.064,.058],'hide',8)
    for t,r in [(.25,.089),(.90,.063)]: tube(side+'_bracer_rim',[a+d*t,a+d*(t+.055)],[r,r],'hide',8)
ellipsoid('R_palm',(.445,-.087,.825),(.067,.048,.086))
for j in range(3):
    x=.405+j*.042
    tube('R_finger_'+str(j),[(x,-.10,.80),(x+.012,-.13,.745),(x+.005,-.165,.725)],[.023,.021,.016],n=7)
    tube('R_talon_'+str(j),[(x+.005,-.165,.737),(x,-.186,.70),(x-.018,-.19,.692)],[.017,.012,.001],'ivory',6)
tube('R_thumb',[(.395,-.08,.84),(.365,-.12,.79),(.37,-.16,.755)],[.026,.022,.002],'ivory',6)
ellipsoid('L_grip_palm',(-.535,-.265,1.16),(.065,.055,.08))
for j in range(3):
    z=1.115+j*.043
    tube('L_gripping_finger_'+str(j),[(-.55,-.28,z),(-.60,-.32,z),(-.565,-.35,z)],[.022,.025,.019],n=7)
tube('L_grip_thumb',[(-.50,-.29,1.20),(-.525,-.35,1.205),(-.555,-.355,1.19)],[.026,.024,.008],'ivory',6)
# Head: wedge muzzle, separate lower jaw, recessed lateral eyes and overhanging brows.
tube('Skull',[(0,.10,1.75),(0,.045,1.80),(0,-.06,1.80),(0,-.135,1.76)],[(.075,.10),(.125,.12),(.13,.10),(.105,.07)],n=10)
tube('Long_upper_muzzle',[(0,-.075,1.765),(0,-.17,1.75),(0,-.31,1.724),(0,-.39,1.71)],[(.105,.072),(.105,.064),(.083,.045),(.075,.036)],n=8)
tube('Lower_jaw',[(0,-.065,1.70),(0,-.18,1.681),(0,-.32,1.675),(0,-.385,1.678)],[(.09,.042),(.098,.033),(.078,.024),(.066,.016)],'ivory',8)
for s,side in [(-1,'L'),(1,'R')]:
    tube(side+'_mouth_seam',[(s*.093,-.13,1.707),(s*.088,-.25,1.698),(s*.072,-.384,1.697)],[.005,.004,.002],'dark',5)
    ellipsoid(side+'_eye_socket',(s*.119,-.091,1.803),(.012,.048,.031),'ridge')
    ellipsoid(side+'_amber_eye',(s*.130,-.105,1.803),(.009,.025,.017),'gold')
    ellipsoid(side+'_slit_pupil',(s*.139,-.11,1.804),(.003,.005,.014),'dark')
    tube(side+'_brow',[(s*.12,-.15,1.824),(s*.136,-.09,1.839),(s*.115,-.015,1.85)],[.018,.027,.019],'ridge',5)
    ellipsoid(side+'_nostril',(s*.065,-.355,1.736),(.009,.017,.008),'ridge')
    leaf(side+'_cheek_fin',(s*.10,-.01,1.79),(s*.19,.09,1.75),.10,(s,0,.3),'skin',.018)
    tube(side+'_swept_horn',[(s*.087,.035,1.874),(s*.13,.11,1.91),(s*.155,.21,1.93),(s*.175,.27,1.98)],[.047,.036,.020,.001],'ivory',7)
    tube(side+'_small_horn',[(s*.073,-.02,1.88),(s*.085,.03,1.93),(s*.10,.11,1.965)],[.027,.018,.001],'ivory',6)
    tube(side+'_tooth',[(s*.088,-.25,1.703),(s*.087,-.25,1.681)],[.009,.001],'ivory',5)
for i,(y,z) in enumerate([(.10,1.83),(.13,1.73),(.13,1.62)]):
    leaf('Neck_crest_'+str(i),(0,y,z+.045),(0,y+.10,z-.04),.095,(1,0,0),'ridge',.035)
# Thick tail sweeps out behind the hips, with an ivory underside and dorsal plates.
tail=[(0,.10,.88),(0,.27,.78),(.015,.44,.60),(.045,.64,.40),(.09,.86,.25),(.17,1.08,.19),(.27,1.30,.18)]
rs=[(.105,.115),(.12,.13),(.10,.115),(.078,.09),(.052,.065),(.029,.04),(.002,.002)]
ob=tube('Tail_curved',tail,rs,n=10)
for m in mats['ivory']: ob.data.materials.append(m)
for p in ob.data.polygons:
    if p.normal.z < -.35: p.material_index=4
for i in range(1,6):
    p=Vector(tail[i]); r=rs[i][1]
    leaf('Tail_dorsal_'+str(i),p+Vector((0,-.065,r*.72)),p+Vector((0,.09,r+.065)),.08*(1-i*.1),(1,0,0),'ridge',.023)
# Dense but broad, sculpted fur wedges in three overlapping tiers.
for layer in range(3):
    count=14 if layer else 12
    for j in range(count):
        a=2*math.pi*(j+layer*.47)/count
        front=max(0,-math.sin(a))
        # Leave throat and central upper chest open.
        if front>.90: continue
        rx=.17+layer*.052; ry=.12+layer*.036
        b=(rx*math.cos(a),ry*math.sin(a),1.50-layer*.035)
        t=((rx+.115)*math.cos(a),(ry+.095)*math.sin(a),1.34-layer*.05+random.uniform(-.025,.025))
        leaf('Mantle_tuft_%d_%02d'%(layer,j),b,t,.12,(math.cos(a),math.sin(a),.45),'fur',.035)
# Diagonal chest harness and broad shaped belt.
tube('Chest_diagonal_strap',[(-.18,-.16,1.43),(-.08,-.174,1.35),(.06,-.167,1.25),(.17,-.13,1.16)],[(.048,.014)]*4,'hide',4)
tube('Waist_belt',[(0,0,1.02),(0,0,1.095)],[(.198,.146),(.197,.146)],'hide',12)
leaf('Diamond_belt_buckle',(0,-.165,1.105),(0,-.181,.99),.13,(0,-1,0),'gold',.022)
for j in range(10):
    a=2*math.pi*j/10
    if math.sin(a)>.8: continue
    b=(.18*math.cos(a),.135*math.sin(a),1.025)
    t=(.29*math.cos(a),.21*math.sin(a),.72+random.uniform(-.035,.035))
    leaf('Hide_skirt_panel_%02d'%j,b,t,.19,(math.cos(a),math.sin(a),.1),'hide',.022)
leaf('Front_loin_panel',(0,-.165,1.025),(0,-.24,.65),.29,(0,-1,0),'hide',.025)
leaf('Front_overlap_panel',(0,-.19,1.01),(0,-.255,.79),.25,(0,-1,0),'fur',.018)
# Spear, faceted leaf blade and wrapped socket.
tube('Spear_shaft',[(-.565,-.31,.02),(-.565,-.31,1.96)],[.018,.018],'hide',8)
tube('Spear_socket',[(-.565,-.31,1.89),(-.565,-.31,1.99)],[.026,.026],'hide',6)
leaf('Spear_stone_blade',(-.565,-.31,1.96),(-.565,-.31,2.24),.12,(0,-1,0),'dark',.034)
for i in range(4): tube('Spear_wrap_'+str(i),[(-.565,-.31,1.90+i*.022),(-.565,-.31,1.912+i*.022)],[.028,.028],'fur',6)
# Presentation camera, neutral ground, one key and soft ambient fill.
groundmat=bpy.data.materials.new('Studio_neutral'); groundmat.diffuse_color=(.66,.66,.66,1); groundmat.use_nodes=True
bs=next(n for n in groundmat.node_tree.nodes if n.type=='BSDF_PRINCIPLED'); bs.inputs['Base Color'].default_value=(.66,.66,.66,1); bs.inputs['Roughness'].default_value=1
bpy.ops.mesh.primitive_plane_add(size=200); ground=bpy.context.object; ground.name='Studio_ground'; ground.data.materials.append(groundmat)
world=bpy.data.worlds.new('Soft_neutral_world'); world.use_nodes=True; scene.world=world
bg=next(n for n in world.node_tree.nodes if n.type=='BACKGROUND'); bg.inputs['Color'].default_value=(.65,.69,.75,1); bg.inputs['Strength'].default_value=.55
ld=bpy.data.lights.new('Upper_left_softbox','AREA'); lo=bpy.data.objects.new('Upper_left_softbox',ld); scene.collection.objects.link(lo); lo.location=(-3,-4,6); ld.energy=450; ld.shape='DISK'; ld.size=4
lo.rotation_euler=(Vector((0,0,1))-lo.location).to_track_quat('-Z','Y').to_euler()
cd=bpy.data.cameras.new('Reference_camera'); cam=bpy.data.objects.new('Reference_camera',cd); scene.collection.objects.link(cam); cam.location=(3,-5,2.7); cam.rotation_euler=(Vector((0,.25,1.05))-cam.location).to_track_quat('-Z','Y').to_euler(); cd.type='ORTHO'; cd.ortho_scale=2.8; scene.camera=cam
scene.render.resolution_x=1000; scene.render.resolution_y=1100; scene.render.resolution_percentage=100
scene.render.image_settings.file_format='PNG'
scene.view_settings.view_transform='Standard'
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        space=area.spaces.active; space.region_3d.view_rotation=cam.rotation_euler.to_quaternion(); space.region_3d.view_distance=3.6; space.region_3d.view_location=(0,.2,1.05)
        space.shading.color_type='MATERIAL'; space.overlay.show_overlays=False
bpy.ops.object.select_all(action='DESELECT'); root.select_set(True); bpy.context.view_layer.objects.active=root
scene['reference']='lizardfolk_turnaround_v01.png, upper row; concept_v01.png furclad'
scene['status']='First Blender mesh study; custom topology, no rig yet'
path=OUT+'/lizardfolk_furclad_v01.blend'
if os.path.exists(path): raise RuntimeError('Refusing to overwrite existing v01 blend')
bpy.ops.wm.save_as_mainfile(filepath=path)
print('Created',len(root.children),'character pieces;',sum(len(o.data.polygons) for o in root.children if o.type=='MESH'),'faces. Saved',path)
