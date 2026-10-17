import bpy, math
from mathutils import Vector
scene=bpy.context.scene; rig=bpy.data.objects['Lizardfolk_RIG']; body=bpy.data.objects['Lizardfolk_BODY']
scene.frame_set(1)
# Wrap the pale belly plates around the underlying body instead of leaving flat side gaps.
adj=[set() for _ in body.data.vertices]
for e in body.data.edges:
    a,b=e.vertices; adj[a].add(b); adj[b].add(a)
seen=set()
profiles=[(.79,.16,.105,0),(.9,.205,.14,0),(1.03,.17,.12,0),(1.15,.18,.125,0),(1.31,.245,.15,0),(1.44,.275,.135,0),(1.50,.115,.10,.015),(1.58,.105,.09,.015),(1.72,.10,.085,-.02)]
def profile(z):
    for a,b in zip(profiles,profiles[1:]):
        if a[0]<=z<=b[0]:
            t=(z-a[0])/(b[0]-a[0]); return [a[j]*(1-t)+b[j]*t for j in [1,2,3]]
    return profiles[-1][1:]
for start in range(len(body.data.vertices)):
    if start in seen: continue
    todo=[start]; ids=[]; seen.add(start)
    while todo:
        i=todo.pop(); ids.append(i)
        for j in adj[i]:
            if j not in seen: seen.add(j); todo.append(j)
    coords=[body.data.vertices[i].co for i in ids]; c=sum(coords,Vector())/len(coords)
    if len(ids)==8 and 1.05<c.z<1.68 and abs(c.x)<.005 and c.y<-.07:
        for i in ids:
            v=body.data.vertices[i]; rx,ry,cy=profile(v.co.z)
            v.co.y=cy-ry*math.sqrt(max(.02,1-(v.co.x/rx)**2))-.004
        # The ridge vertex remains slightly in front, preserving the scute's planes.
        body.data.vertices[ids[-1]].co.y-=.003
body.data.update()
# Make the shared skeleton easier to navigate.
for title,names in [('Body',[b.name for b in rig.data.bones if not b.name.startswith(('mantle','skirt','spear'))]),('Outfit secondary',[b.name for b in rig.data.bones if b.name.startswith(('mantle','skirt'))]),('Equipment',['spear'])]:
    bc=rig.data.collections.get(title) or rig.data.collections.new(title)
    for name in names: bc.assign(rig.data.bones[name])
for layer in rig.animation_data.action.layers:
    for strip in layer.strips:
        for bag in strip.channelbags:
            for fc in bag.fcurves:
                if not any(m.type=='CYCLES' for m in fc.modifiers): fc.modifiers.new('CYCLES')
# Clothing is removable both as a collection and with a dedicated view layer.
for col in scene.collection.children:
    if col.name.startswith(('02','03')):
        for ob in col.objects: ob.hide_set(False)
bpy.context.view_layer.name='Dressed • Furclad'
vl=scene.view_layers.get('Body Only') or scene.view_layers.new('Body Only')
for lc in vl.layer_collection.children:
    if lc.name.startswith(('02','03')): lc.exclude=True
vl.use=False
text=bpy.data.texts.get('START HERE — Lizardfolk v03') or bpy.data.texts.new('START HERE — Lizardfolk v03')
text.clear(); text.write('''LIZARDFOLK v03 — MODULAR OUTFIT / IDLE TEST

Space plays the five-second idle loop: frames 1–120 at 24 fps.
Frame 121 repeats frame 1; the action also has cyclic curves.
Select Lizardfolk_RIG and enter Pose Mode to inspect the 32 bones.
Bone L/R uses the CHARACTER\'S anatomy: +X is left; -X is right.

01 BODY: full underlying body, horns, neck scales, eyes and claws.
02 OUTFIT: five independent garment meshes (mantle, skirt, harness, two cuffs).
03 EQUIPMENT: spear, attached to the right hand through its own bone.
00 RIG: one skeleton used by body AND all outfit pieces.

Switch the top-right View Layer from Dressed to Body Only to inspect without clothes,
or hide collection 02 in the Outliner. Body Only is excluded from batch rendering.
Replacement armor/clothes should target this skeleton and reuse its vertex-group names.
Mantle/skirt secondary bones are optional for rigid armor; use chest/pelvis weights instead.

Animation: breathing, a small head glance, relaxed left wrist, tail sway and subtle garment motion.
The cloth movement is BONE-DRIVEN, not a cloth physics simulation.
This is an initial deformation rig; it has no IK, full finger controls or extreme-pose validation.
''')
# Validate bindings, loop closure and planted feet in evaluated geometry.
for ob in rig.children:
    if ob.type=='MESH':
        sums=[sum(g.weight for g in v.groups) for v in ob.data.vertices]
        assert all(abs(s-1)<1e-5 for s in sums),(ob.name,min(sums),max(sums))
def evaluated(frame):
    scene.frame_set(frame); deps=bpy.context.evaluated_depsgraph_get(); eo=body.evaluated_get(deps); me=eo.to_mesh(); pts=[eo.matrix_world@v.co for v in me.vertices]; eo.to_mesh_clear(); return pts
p0=evaluated(1); p1=evaluated(121)
print('Max loop endpoint vertex delta:',max((a-b).length for a,b in zip(p0,p1)))
footids=[i for i,v in enumerate(body.data.vertices) if any(body.vertex_groups[g.group].name.startswith('foot.') and g.weight>.999 for g in v.groups)]
print('Foot movement at frame 61:',max((evaluated(61)[i]-p0[i]).length for i in footids))
scene.frame_set(1)
bpy.ops.wm.save_as_mainfile(filepath='C:/Users/mchov/code/facet/art/subjects/lizardfolk/lizardfolk_rigged_v03.blend')
print('Bindings normalized; body-only view layer created; cyclic idle ready.')
