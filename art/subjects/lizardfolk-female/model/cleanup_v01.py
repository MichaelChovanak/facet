"""Generated female cleanup. Run inside Blender; source GLB stays untouched.
Intermediate modeling coordinates retain source Z, centered X/Y; delivery is meters.
"""
import bpy, bmesh, math, sys, json
from pathlib import Path
from mathutils import Vector, Matrix
ROOT=Path(r'C:\Users\mchov\code\facet\art')
sys.path.insert(0,str(ROOT/'tools'))
import facet_blender as fb
OUT=ROOT/'subjects/lizardfolk-female/model'
scene=bpy.data.scenes.new('Facet_Female_Cleanup_v01')
bpy.context.window.scene=scene
scene.unit_settings.system='METRIC'
raw=bpy.data.objects['SM_Female_Hunyuan_Raw_v01']
base=raw.copy(); base.data=raw.data.copy(); base.name='cleanup-working'
scene.collection.objects.link(base)
bpy.context.view_layer.objects.active=base; base.select_set(True)
for v in base.data.vertices:
    v.co.x+=.11; v.co.y+=.14
    x,y,z=v.co
    if .57<z<.69 and y>-.03:
        v.co.x=max(-.115,min(.115,x))
    # Collapse the unsupported hanging mane onto the back envelope before
    # voxel union. The face, horns and shoulder fur silhouette stay intact.
    if z>.21 and y>.105 and abs(x)<.30:
        rear=.105 if z<.52 else (.105-.10*min(1,(z-.52)/.16) if z<.68 else .10)
        if z<.68: v.co.x=max(-.115,min(.115,v.co.x))
        v.co.y=min(y,rear)
base.data.update()
for center,radii in [((0,.065,.80),(.17,.12,.16)),((0,.015,.61),(.105,.105,.17)),((0,.02,.36),(.22,.12,.19))]:
    b=fb.blob('back-anatomy',center,radii,fb.material('temporary','#3D754D'),jitter=0)
    b.select_set(True)
bpy.context.view_layer.objects.active=base
bpy.ops.object.join()
rem=base.modifiers.new('Unify collapsed mane','REMESH'); rem.mode='VOXEL'; rem.voxel_size=.007; rem.use_smooth_shade=False
bpy.ops.object.modifier_apply(modifier=rem.name)
sm=base.modifiers.new('Remove scan noise','SMOOTH'); sm.factor=1; sm.iterations=3
bpy.ops.object.modifier_apply(modifier=sm.name)
dec=base.modifiers.new('Facet silhouette reduction','DECIMATE'); dec.ratio=min(1,8000/sum(len(p.vertices)-2 for p in base.data.polygons)); dec.use_collapse_triangulate=True
bpy.ops.object.modifier_apply(modifier=dec.name)
mats=[fb.material('Female_'+n,c) for n,c in [('skin','#3D754D'),('ivory','#D9C9A0'),('fur','#A38761'),('hide','#75573D'),('dark','#42484B'),('amber','#C18A45')]]
base.data.materials.clear()
for m in mats: base.data.materials.append(m)
def color(p):
    x,y,z=p; a=abs(x)
    if z>.90 and a>.12: return 1
    if z>.67:
        if z<.765 and y<-.12: return 1
        return 0
    if z>.48 and a<.16: return 1 if y<-.04 else 0
    if .28<z<.59 and a<.30:
        if z>.47: return 2
        return 3
    if .11<z<.29 and a<.25: return 3
    if .025<z<.11 and a<.24: return 1 if y<-.08 else 0
    if -.30<z<.025 and a<.34 and y<.34:
        return 2 if z>-.10 else 3
    if -.41<z<-.30 and a<.11 and y<-.1: return 3
    if -.015<z<.10 and a>.40: return 3
    if z<-.90 and y<-.11: return 1
    return 0
for p in base.data.polygons:
    p.use_smooth=False; p.material_index=color(p.center)
scene.render.engine='BLENDER_WORKBENCH'; scene.display.shading.color_type='MATERIAL'
scene.display.shading.show_cavity=True
scene.view_settings.view_transform='Standard'
print('base',len(base.data.polygons))
