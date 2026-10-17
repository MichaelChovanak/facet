"""Run on the v02 Blender study. Produces independent body/outfit meshes and an idle rig."""
import bpy, bmesh, math, random, ast, os
from mathutils import Vector, Matrix
OUT='C:/Users/mchov/code/facet/art/subjects/lizardfolk'
DEST=OUT+'/lizardfolk_rigged_v03.blend'
if os.path.exists(DEST): raise RuntimeError('v03 already exists; refusing to overwrite')
scene=bpy.context.scene
root=bpy.data.objects['Lizardfolk_Furclad_v02']
random.seed(42)
tree=ast.parse(open(OUT+'/build_furclad_v01.py',encoding='utf-8').read())
defs=ast.Module(body=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in ['mesh','tube','ellipsoid']],type_ignores=[])
exec(compile(defs,'mesh_helpers','exec'))
mats={n:[bpy.data.materials[n+k] for k in ['0.96','1','1.04']] for n in ['skin','ridge','ivory','fur','hide','dark','gold']}

# Sink horn roots into the skull; add low green sockets that overlap both surfaces.
for ob in list(root.children):
    if '_swept_horn' in ob.name or '_small_horn' in ob.name:
        for v in ob.data.vertices: v.co.z-=.052 if '_swept_' in ob.name else .046
for s in [-1,1]:
    ellipsoid('Horn_socket_main_'+str(s),(s*.087,.035,1.819),(.052,.055,.037))
    ellipsoid('Horn_socket_small_'+str(s),(s*.073,-.020,1.827),(.032,.036,.026))
# Replace nape leaves with thick, embedded wedges. Their buried bases are inside the neck.
for ob in list(root.children):
    if ob.name.startswith('Nape_crest'): bpy.data.objects.remove(ob,do_unlink=True)
for i,(z,y) in enumerate([(1.79,.065),(1.70,.055),(1.61,.055)]):
    vs=[(-.028,y,z+.046),(.028,y,z+.046),(.025,y,z-.045),(-.025,y,z-.045),
        (-.016,y+.12,z-.005),(.016,y+.12,z-.005),(0,y+.11,z-.055)]
    mesh('Nape_attached_%d'%i,vs,[(0,1,5,4),(1,2,6,5),(2,3,6),(3,0,4,6),(4,5,6),(3,2,1,0)],'ridge')
# Anatomical left is +X because the character faces -Y. Rebuild its open palm and thumb.
for ob in list(root.children):
    if ob.name.startswith(('R_palm','R_digit','R_thumb')) or (ob.name.startswith('R_claw_') and any((ob.matrix_world@v.co).z>.6 for v in ob.data.vertices)):
        bpy.data.objects.remove(ob,do_unlink=True)
ellipsoid('Left_hand_palm',(.445,-.09,.821),(.065,.043,.076))
for j,x in enumerate([.403,.443,.483]):
    dz=.012*abs(j-1)
    tube('Left_hand_digit_%d'%j,[(x,-.093,.799),(x,-.105,.756+dz),(x+.003,-.135,.720+dz),(x+.004,-.157,.716+dz)],[.021,.023,.018,.014],n=7)
    tube('Left_hand_claw_%d'%j,[(x+.004,-.149,.727+dz),(x+.003,-.177,.701+dz),(x-.005,-.190,.699+dz)],[.016,.011,.001],'ivory',7)
tube('Left_hand_thumb',[(.493,-.088,.847),(.531,-.113,.824),(.547,-.145,.793),(.534,-.169,.779)],[.025,.024,.020,.016],n=7)
tube('Left_hand_thumb_claw',[(.534,-.165,.788),(.521,-.187,.770),(.505,-.191,.772)],[.016,.010,.001],'ivory',7)
# Correct the gripping thumb as green flesh with a small separate claw, not an ivory finger.
for ob in list(root.children):
    if ob.name.startswith('L_grip_thumb'): bpy.data.objects.remove(ob,do_unlink=True)
tube('Right_hand_thumb', [(-.490,-.285,1.204),(-.515,-.331,1.218),(-.548,-.358,1.195)],[.027,.026,.019],n=7)
tube('Right_hand_thumb_claw',[(-.548,-.358,1.199),(-.569,-.358,1.176),(-.571,-.344,1.171)],[.018,.010,.001],'ivory',7)

# Bake mesh coordinates so every bind weight is computed in the same model space.
bpy.context.view_layer.update()
pieces=list(root.children)
for ob in pieces:
    if ob.type!='MESH': continue
    ob.data.transform(ob.matrix_world); ob.parent=None; ob.matrix_world=Matrix.Identity(4)
    bm=bmesh.new(); bm.from_mesh(ob.data); bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces)); bm.to_mesh(ob.data); bm.free()
def collection(name):
    c=bpy.data.collections.new(name); scene.collection.children.link(c); return c
body_col=collection('01 • BODY — hide outfit to inspect')
outfit_col=collection('02 • OUTFIT — Furclad (swappable)')
equipment_col=collection('03 • EQUIPMENT — Spear')
rig_col=collection('00 • RIG — shared skeleton')
studio_col=collection('04 • STUDIO')
def move(ob,col):
    for c in list(ob.users_collection): c.objects.unlink(ob)
    col.objects.link(ob)
for ob in list(scene.objects):
    if ob not in pieces and ob!=root: move(ob,studio_col)

ad=bpy.data.armatures.new('Lizardfolk_shared_skeleton')
rig=bpy.data.objects.new('Lizardfolk_RIG',ad); rig_col.objects.link(rig)
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True); bpy.context.view_layer.objects.active=rig
bpy.ops.object.mode_set(mode='EDIT')
def bone(name,head,tail,parent=None):
    b=ad.edit_bones.new(name); b.head=head; b.tail=tail
    if parent: b.parent=ad.edit_bones[parent]
    return b
bone('root',(0,0,0),(0,0,.25))
bone('pelvis',(0,0,.86),(0,0,1.04),'root')
bone('spine',(0,0,1.04),(0,0,1.27),'pelvis')
bone('chest',(0,0,1.27),(0,0,1.48),'spine')
bone('neck',(0,0,1.48),(0,-.01,1.70),'chest')
bone('head',(0,-.01,1.70),(0,-.12,1.85),'neck')
for side,s in [('L',1),('R',-1)]:
    shoulder=(s*.27,0,1.42)
    elbow=(.385,-.028,1.13) if s>0 else (-.38,-.06,1.16)
    wrist=(.44,-.085,.87) if s>0 else (-.52,-.26,1.16)
    fingertip=(.445,-.14,.745) if s>0 else (-.565,-.33,1.16)
    bone('clavicle.'+side,(s*.04,0,1.43),shoulder,'chest')
    bone('upper_arm.'+side,shoulder,elbow,'clavicle.'+side)
    bone('forearm.'+side,elbow,wrist,'upper_arm.'+side)
    bone('hand.'+side,wrist,fingertip,'forearm.'+side)
    bone('thigh.'+side,(s*.14,0,.88),(s*.19,-.045,.51),'pelvis')
    bone('shin.'+side,(s*.19,-.045,.51),(s*.235,.02,.12),'thigh.'+side)
    bone('foot.'+side,(s*.235,.02,.12),(s*.235,-.18,.05),'shin.'+side)
tail_pts=[(0,.10,.88),(.015,.44,.60),(.09,.84,.25),(.21,1.01,.19),(.37,1.2,.18)]
for i in range(4): bone('tail.%02d'%(i+1),tail_pts[i],tail_pts[i+1],'pelvis' if i==0 else 'tail.%02d'%i)
for side,s in [('L',1),('R',-1)]:
    bone('mantle.'+side,(s*.17,0,1.50),(s*.36,0,1.26),'chest')
    bone('skirt.'+side,(s*.17,0,1.02),(s*.27,0,.72),'pelvis')
bone('mantle.back',(0,.10,1.49),(0,.23,1.28),'chest')
bone('skirt.front',(0,-.13,1.02),(0,-.23,.67),'pelvis')
bone('skirt.back',(0,.12,1.02),(0,.21,.72),'pelvis')
bone('spear',(-.565,-.31,1.16),(-.565,-.31,1.8),'hand.R')
bpy.ops.object.mode_set(mode='OBJECT')
rig.show_in_front=True; ad.display_type='OCTAHEDRAL'
rig['usage']='Pose mode. L/R are anatomical: L = +X, R = -X. Idle loop frames 1–120; frame 121 repeats frame 1.'
rig['outfit_workflow']='Toggle collection 02 to remove all clothes. Bind replacement garments to this armature using the same bone names. Body is complete underneath.'

def smooth(a,b,x):
    t=max(0,min(1,(x-a)/(b-a))); return t*t*(3-2*t)
def pair(a,b,t): return {a:1-t,b:t}
def trunk(z):
    if z<1.14: return pair('pelvis','spine',smooth(.96,1.14,z))
    return pair('spine','chest',smooth(1.18,1.42,z))
def neckweights(z):
    if z<1.58: return pair('chest','neck',smooth(1.45,1.58,z))
    return pair('neck','head',smooth(1.60,1.73,z))
def tailweights(y):
    centers=[.20,.60,.92,1.12]
    if y<=centers[0]: return {'tail.01':1}
    for i in range(3):
        if y<=centers[i+1]: return pair('tail.%02d'%(i+1),'tail.%02d'%(i+2),smooth(centers[i],centers[i+1],y))
    return {'tail.04':1}
groups={}
for ob in pieces:
    if ob.type!='MESH': continue
    name=ob.name; center=sum((v.co for v in ob.data.vertices),Vector())/len(ob.data.vertices)
    side='L' if center.x>0 else 'R'
    if name.startswith('Mantle_'): category='Mantle'
    elif name.startswith(('Hide_','Loincloth_')): category='Skirt'
    elif name.startswith(('Waist_belt','Diamond_','Chest_diagonal')): category='Harness'
    elif 'bracer' in name: category='Cuff.'+side
    elif name.startswith('Spear_'): category='Spear'
    else: category='Body'
    groups.setdefault(category,[]).append(ob)
    col=body_col if category=='Body' else equipment_col if category=='Spear' else outfit_col
    move(ob,col)
    for v in ob.data.vertices:
        p=v.co; z=p.z
        if category=='Spear': w={'spear':1}
        elif category=='Mantle':
            b='mantle.back' if center.y>.11 and abs(center.x)<.18 else 'mantle.'+side
            w=pair('chest',b,.75*(1-smooth(1.28,1.55,z)))
        elif category=='Skirt':
            b='skirt.front' if center.y<-.10 and abs(center.x)<.17 else 'skirt.back' if center.y>.10 and abs(center.x)<.17 else 'skirt.'+side
            w=pair('pelvis',b,1-smooth(.75,1.025,z))
        elif category.startswith('Cuff'): w={'forearm.'+side:1}
        elif category=='Harness': w=trunk(z) if name.startswith('Chest_') else {'pelvis':1}
        elif name.startswith('Tail_'): w=tailweights(p.y)
        elif name.startswith(('Belly_scute','Body_contoured')): w=trunk(z) if z<1.48 else neckweights(z)
        elif name=='Neck' or name.startswith('Nape_attached'): w=neckweights(z)
        elif '_arm_sculpt' in name:
            elbow=Vector((.385,-.028,1.13) if side=='L' else (-.38,-.06,1.16))
            # Blend a short band around the elbow along the upper/lower arm path.
            upper=Vector((.27,0,1.42) if side=='L' else (-.27,0,1.42))
            axis=(elbow-upper).normalized(); d=(p-elbow).dot(axis)
            w=pair('upper_arm.'+side,'forearm.'+side,smooth(-.07,.07,d))
        elif '_thigh_sculpt' in name: w=pair('shin.'+side,'thigh.'+side,smooth(.48,.59,z))
        elif '_calf_sculpt' in name:
            w=pair('foot.'+side,'shin.'+side,smooth(.11,.21,z)) if z<.3 else pair('shin.'+side,'thigh.'+side,smooth(.48,.59,z))
        elif name.startswith(('Left_hand','Right_hand')) or '_grip' in name: w={'hand.'+side:1}
        elif z<.32: w={'foot.'+side:1}
        else: w={'head':1}
        for bn,weight in w.items():
            if weight>1e-7:
                vg=ob.vertex_groups.get(bn) or ob.vertex_groups.new(name=bn); vg.add([v.index],weight,'REPLACE')

def join_parts(items,name):
    bpy.ops.object.select_all(action='DESELECT')
    for ob in items: ob.select_set(True)
    bpy.context.view_layer.objects.active=items[0]; bpy.ops.object.join(); ob=bpy.context.object; ob.name=name
    mod=ob.modifiers.new('Shared skeleton deformation','ARMATURE'); mod.object=rig; mod.use_deform_preserve_volume=True
    ob.parent=rig; ob.matrix_parent_inverse=rig.matrix_world.inverted()
    return ob
bound=[]
for category,items in groups.items():
    name='Lizardfolk_BODY' if category=='Body' else 'Equipment_Spear' if category=='Spear' else 'Outfit_Furclad_'+category
    bound.append(join_parts(items,name))
bpy.data.objects.remove(root,do_unlink=True)

# Five-second loop: feet stay planted, torso breathes, head looks slightly around,
# the relaxed wrist flexes, and mantle/skirt/tail have small delayed motions.
scene.frame_start=1; scene.frame_end=120; scene.render.fps=24
for pb in rig.pose.bones: pb.rotation_mode='XYZ'
animated=['spine','chest','neck','head','hand.L','forearm.L','tail.01','tail.02','tail.03','tail.04','mantle.L','mantle.R','mantle.back','skirt.L','skirt.R','skirt.front','skirt.back']
for frame in range(1,122,5):
    phase=2*math.pi*(frame-1)/120
    wave=lambda offset=0: math.sin(phase+offset)-math.sin(offset)
    for name in animated:
        pb=rig.pose.bones[name]; pb.rotation_euler=(0,0,0); pb.scale=(1,1,1)
    rig.pose.bones['spine'].rotation_euler[2]=.006*wave()
    rig.pose.bones['chest'].rotation_euler[0]=.006*wave(.4)
    rig.pose.bones['chest'].scale=(1+.007*wave(),1+.004*wave(),1+.006*wave())
    rig.pose.bones['neck'].rotation_euler[2]=.012*wave(.5)
    rig.pose.bones['head'].rotation_euler[1]=.045*wave(.3)
    rig.pose.bones['head'].rotation_euler[0]=.012*wave(1.1)
    rig.pose.bones['forearm.L'].rotation_euler[1]=.012*wave(.8)
    rig.pose.bones['hand.L'].rotation_euler[0]=.035*wave(1.2)
    for i in range(4): rig.pose.bones['tail.%02d'%(i+1)].rotation_euler[2]=(.025+.006*i)*wave(-i*.55)
    for i,name in enumerate(['mantle.L','mantle.R','mantle.back']): rig.pose.bones[name].rotation_euler[0]=.012*wave(-.35-i*.2)
    for i,name in enumerate(['skirt.L','skirt.R','skirt.front','skirt.back']): rig.pose.bones[name].rotation_euler[0]=.012*wave(-.7-i*.25)
    for name in animated:
        pb=rig.pose.bones[name]; pb.keyframe_insert(data_path='rotation_euler',frame=frame,group=name)
        if name=='chest': pb.keyframe_insert(data_path='scale',frame=frame,group=name)
rig.animation_data.action.name='Idle_Breathe_Tail_5sec'
rig.animation_data.action.use_fake_user=True
scene.frame_set(1)
scene.name='Lizardfolk • Modular rig v03'
scene['status']='Modular body and outfit; weighted shared rig; five-second bone-driven idle'
scene['preview']='Play timeline (Space): 1–120 at 24 fps. Frame 121 is the matching loop endpoint.'
bpy.ops.object.select_all(action='DESELECT'); rig.select_set(True); bpy.context.view_layer.objects.active=rig
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        area.spaces.active.overlay.show_overlays=False
scene.render.filepath=OUT+'/lizardfolk_rigged-preview_v01.png'
bpy.ops.wm.save_as_mainfile(filepath=DEST)
print('Saved',DEST,'bones',len(ad.bones),'bound meshes',len(bound))
print('Collections:',[c.name for c in scene.collection.children])
print('Action:',rig.animation_data.action.name,'frames',scene.frame_start,scene.frame_end)
