import bpy, math, random
from mathutils import Vector
scene=bpy.context.scene
root=bpy.data.objects['Lizardfolk_Furclad_v01']
for ob in root.children:
    if ob.name.startswith('Mantle_tuft'):
        for v in ob.data.vertices:
            v.co.x*=1.25; v.co.y*=1.22; v.co.z=1.55+(v.co.z-1.55)*1.14
    if ob.name.startswith('Belly_scute'):
        center=sum((v.co for v in ob.data.vertices),Vector())/len(ob.data.vertices)
        for v in ob.data.vertices:
            v.co.z=center.z+(v.co.z-center.z)*1.16
            v.co.y=center.y+(v.co.y-center.y)*.45
def tuft(name,b,t,w):
    b=Vector(b); t=Vector(t); d=t-b; n=Vector((0,-1,.2)).normalized(); u=d.cross(n).normalized()*w/2
    ps=[b-u*.55,b+u*.55,b+d*.32+u,b+d*.70+u*.6,t,b+d*.70-u*.6,b+d*.32-u]
    vs=[tuple(p) for p in ps]+[tuple(b+d*.42+n*.025)]
    me=bpy.data.meshes.new(name); me.from_pydata(vs,[],[(i,(i+1)%7,7) for i in range(7)]+[tuple(reversed(range(7)))]); me.update()
    ob=bpy.data.objects.new(name,me); scene.collection.objects.link(ob); ob.parent=root
    for k in ['0.96','1','1.04']: me.materials.append(bpy.data.materials['fur'+k])
    for p in me.polygons: p.material_index=random.choice([0,1,1,1,2])
for s in [-1,1]:
    for i in range(4):
        x=.12+i*.06
        tuft('Mantle_front_%s_%s'%(s,i),(s*x,-.12,1.50-i*.014),(s*(x+.02+i*.018),-.22+i*.015,1.235+i*.018),.145)
    for i in range(3):
        x=.11+i*.07
        tuft('Mantle_collar_%s_%s'%(s,i),(s*x,-.10,1.54),(s*(x+.04),-.218+i*.01,1.37+i*.008),.135)
# A softer curved tail tip, less spear-like than the first pass.
for ob in root.children:
    if ob.name.startswith('Tail_'):
        for v in ob.data.vertices:
            if v.co.y>.8:
                v.co.x+=(v.co.y-.8)*.20
                v.co.y=.8+(v.co.y-.8)*.80
scene.camera.location=(3,-5,2.3)
scene.camera.rotation_euler=(Vector((0,.18,1.10))-scene.camera.location).to_track_quat('-Z','Y').to_euler()
scene.camera.data.ortho_scale=2.65
for area in bpy.context.screen.areas:
    if area.type=='VIEW_3D':
        area.spaces.active.region_3d.view_rotation=scene.camera.rotation_euler.to_quaternion()
        area.spaces.active.region_3d.view_location=(0,.2,1.1)
        area.spaces.active.region_3d.view_distance=3.5
        area.spaces.active.shading.type=next(i.identifier for i in bpy.types.View3DShading.bl_rna.properties['type'].enum_items if i.identifier=='MATERIAL')
scene.render.filepath='C:/Users/mchov/code/facet/art/subjects/lizardfolk/lizardfolk_blender-study_v01.png'
bpy.ops.wm.save_as_mainfile(filepath='C:/Users/mchov/code/facet/art/subjects/lizardfolk/lizardfolk_furclad_v01.blend')
bpy.ops.render.render(write_still=True)
print('Refined mantle and scutes; rendered studio study.')
