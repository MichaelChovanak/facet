"""Facet male head study. Execute inside Blender. Only owns the named trial scene.

build_face() updates face modules without replacing cameras or ornament modules.
add_identity() separately manages horns, crest and small facial details.
"""
import bpy, bmesh, math, json
from pathlib import Path
from mathutils import Vector

ROOT = Path(r'C:/Users/mchov/code/facet/art/subjects/lizardfolk-head-trial')
SCENE = 'Facet_MaleHead_Trial'
P = dict(eye_spacing=0.132, eye_width=0.083, eye_height=0.078,
         eye_angle=40.0, eye_z=0.307, eye_y=-0.105,
         skull_width=1.0, skull_height=1.0, muzzle_length=0.88,
         neck_shortening=.055, muzzle_depth=1.0, brow_lift=0.0, jaw_depth=1.0, horn_sweep=1.0)

def scene():
    return bpy.data.scenes[SCENE]

def collection(name):
    s=scene()
    c=s.collection.children.get(name)
    if c is None:
        c=bpy.data.collections.new(name); s.collection.children.link(c)
    return c

def linear(v):
    return v/12.92 if v<=0.04045 else ((v+0.055)/1.055)**2.4

def material(role, rgb):
    name='MAT_Trial_'+role
    m=bpy.data.materials.get(name) or bpy.data.materials.new(name)
    m.use_nodes=True
    c=tuple(linear(int(rgb[i:i+2],16)/255) for i in (0,2,4))
    n=next(n for n in m.node_tree.nodes if n.type=='BSDF_PRINCIPLED')
    n.inputs['Base Color'].default_value=(*c,1)
    n.inputs['Roughness'].default_value=1
    n.inputs['Metallic'].default_value=0
    if 'Specular IOR Level' in n.inputs: n.inputs['Specular IOR Level'].default_value=0
    m.diffuse_color=(*c,1)
    return m

def mats():
    return [material('Skin','3D754D'),material('Pale','D9C9A0'),
            material('Amber','C18A45'),material('Dark','42484B'),
            material('Ridge','326440'),material('AmberLight','D9A34E')]

def remove(name):
    o=scene().objects.get(name)
    if o:
        mesh=o.data if o.type=='MESH' else None
        bpy.data.objects.remove(o,do_unlink=True)
        if mesh and mesh.users==0: bpy.data.meshes.remove(mesh)

def mesh(name,verts,faces,mi=0,indices=None):
    remove(name)
    verts=[(v[0],v[1],v[2]-P['neck_shortening']*min(1,max(0,v[2]/.20))) for v in verts]
    me=bpy.data.meshes.new(name+'_Mesh'); me.from_pydata(verts,[],faces); me.update()
    for m in mats(): me.materials.append(m)
    for i,p in enumerate(me.polygons): p.material_index=indices[i] if indices else mi
    bm=bmesh.new(); bm.from_mesh(me)
    bmesh.ops.remove_doubles(bm,verts=list(bm.verts),dist=0.000001)
    bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces))
    bmesh.ops.triangulate(bm,faces=list(bm.faces))
    bm.to_mesh(me); bm.free()
    for p in me.polygons:p.use_smooth=False
    o=bpy.data.objects.new(name,me); collection('COL_Head').objects.link(o)
    o['trial_owned']=True
    return o

def ring_solid(name,rings,mi=0):
    # rings are lists of cross-section points, each with same vertex count.
    n=len(rings[0]);v=[p for r in rings for p in r];f=[]
    for j in range(len(rings)-1):
        for i in range(n):f.append((j*n+i,j*n+(i+1)%n,(j+1)*n+(i+1)%n,(j+1)*n+i))
    f += [tuple(reversed(range(n))),tuple((len(rings)-1)*n+i for i in range(n))]
    return mesh(name,v,f,mi)

def tube(name,points,radii,mi=0,n=6):
    rings=[]
    for i,(p,r) in enumerate(zip(points,radii)):
        p=Vector(p)
        d=Vector(points[min(i+1,len(points)-1)])-Vector(points[max(0,i-1)])
        d.normalize(); u=d.cross(Vector((0,0,1)))
        if u.length<0.01:u=d.cross(Vector((0,1,0)))
        u.normalize();w=d.cross(u).normalized()
        rings.append([p+r*(math.cos(2*math.pi*k/n)*u+math.sin(2*math.pi*k/n)*w) for k in range(n)])
    return ring_solid(name,rings,mi)

def transform(p):
    x,y,z=p
    if y<-.10:y=-.10+(y+.10)*P['muzzle_length']
    if y<-.15:z=.23+(z-.23)*P['muzzle_depth']
    return (x*P['skull_width'],y,z*P['skull_height'])

def eye_frame(side):
    a=math.radians(P['eye_angle'])
    normal=Vector((side*math.sin(a),-math.cos(a),0))
    tangent=Vector((side*math.cos(a),math.sin(a),0))
    center=Vector((side*P['eye_spacing']/2,P['eye_y'],P['eye_z']))
    return center,tangent,normal

def eye_ring(side,scale=1,depth=0):
    c,t,n=eye_frame(side); r=[]
    for k in range(12):
        a=2*math.pi*k/12
        u=math.cos(a)*P['eye_width']/2*scale
        z=math.sin(a)*P['eye_height']/2*scale*.85
        # Outer corner mildly higher, no scowling brow.
        z+=u*0.18
        if k in (1,2,3,4,5): z=min(z,.025*scale+u*.12)
        r.append(c+t*u+Vector((0,0,z))+n*depth)
    return r

def build_face():
    # Front surface is a connected cage around true eye openings.
    verts=[];faces=[];inds=[];outloops=[]
    def addface(f,mi=0):faces.append(tuple(f));inds.append(mi)
    for side in [1,-1]:
        outline=[(.132,-.025,.315),(.120,-.035,.355),(.075,-.060,.375),
                 (.000,-.070,.385),(.000,-.115,.352),(.000,-.165,.310),
                 (.000,-.243,.280),(.078,-.218,.267),(.105,-.125,.270),
                 (.126,-.055,.285),(.136,-.005,.290),(.138,.005,.305)]
        outer=[Vector(transform((side*x,y,z))) for x,y,z in outline]
        inner=eye_ring(side,1,0)
        rim=eye_ring(side,1.24,-.003)
        # Upper ridge's connected outer edge projects slightly above the eye.
        for k in range(1,6):
            rim[k].z+=P['brow_lift']+.009
            rim[k]+=eye_frame(side)[2]*.018
        start=len(verts)
        verts.extend(inner);verts.extend(rim);verts.extend(outer)
        outloops.append(list(range(start+24,start+36)))
        for k in range(12):
            j=(k+1)%12
            addface((start+k,start+j,start+12+j,start+12+k),4 if k<6 else 0)
            addface((start+12+k,start+12+j,start+24+j,start+24+k),0)
        # Small socket tunnel closes onto the eye insert; no detached eye bezel.
        back=eye_ring(side,0.94,-.013);off=len(verts);verts.extend(back)
        for k in range(12):addface((start+k,start+(k+1)%12,off+(k+1)%12,off+k),4)
        addface(tuple(off+k for k in reversed(range(12))),4)
        # Eye insert: low convex amber lens, with a closed back.
        c,t,n=eye_frame(side)
        ring=eye_ring(side,.985,-.0002)
        ev=ring+[c+n*.004];ef=[(k,(k+1)%12,12) for k in range(12)]
        ef.append(tuple(reversed(range(12))))
        mesh('SM_Eye_'+('R' if side==1 else 'L'),ev,ef,1)
        iv=[c+t*(.025*math.cos(2*math.pi*k/12))+Vector((0,0,.029*math.sin(2*math.pi*k/12)))+n*.0035 for k in range(12)]
        iv.append(c+n*.005)
        mesh('SM_Iris_'+('R' if side==1 else 'L'),iv,ef,2)
        # Large, elongated pupil, faceted and matte.
        pv=[]
        for k in range(10):
            a=2*math.pi*k/10
            pv.append(c+t*(.012*math.cos(a))+Vector((0,0,.024*math.sin(a)))+n*.006)
        pv.append(c+n*.007)
        pf=[(k,(k+1)%10,10) for k in range(10)]+[tuple(reversed(range(10)))]
        mesh('SM_Pupil_'+('R' if side==1 else 'L'),pv,pf,3)
    # Sew outer boundary to the back of the skull, including the underside.
    # Boundary traverses right temple to muzzle then left temple back to crown.
    order=[3,2,1,0,11,10,9,8,7,6]
    # Give the nose a blunt vertical face rather than folding it to the skull back.
    for loop in outloops:
        old6,old7=loop[6],loop[7]
        new6=len(verts);verts.append(Vector((verts[old6].x,verts[old6].y+.008,.239)))
        new7=len(verts);verts.append(Vector((verts[old7].x,verts[old7].y+.004,.242)))
        addface((old6,old7,new7,new6))
        addface((old7,loop[8],new7))
        loop[6]=new6;loop[7]=new7
    # Continuous pale cheek/jaw band shares the skull boundary exactly.
    # This replaces the overlapping standalone jaw and its cream slivers.
    for loop in outloops:
        upper=[loop[i] for i in range(6,11)]
        middle=[];lower=[]
        for k,idx in enumerate(upper):
            p=verts[idx]
            middle.append(len(verts))
            verts.append(Vector((p.x*1.015,p.y+.002,p.z-[.014,.015,.026,.029,.026][k])))
        for k,idx in enumerate(upper):
            p=verts[idx]
            lower.append(len(verts))
            verts.append(Vector((p.x*.78,p.y+.012,p.z-[.044,.038,.058,.060,.055][k]*P['jaw_depth'])))
        for k in range(4):
            addface((upper[k],upper[k+1],middle[k+1],middle[k]),1)
            addface((middle[k],middle[k+1],lower[k+1],lower[k]),1)
        addface((upper[-1],loop[11],lower[-1],middle[-1]),0)
        for k in range(5):loop[6+k]=lower[k]
    boundary=[outloops[0][i] for i in order]+[outloops[1][i] for i in reversed(order[1:-1])]
    # Two shrinking sections round the occiput, rather than a large planar box.
    rear=[]
    for i in boundary:
        p=verts[i]
        rear.append(Vector((p.x*.73,.055+(1-abs(p.z-.285)/.1)*.025,.285+(p.z-.285)*.82)))
    off=len(verts);verts.extend(rear)
    for k in range(len(boundary)):
        j=(k+1)%len(boundary)
        color=1 if verts[boundary[k]].z<.235 and verts[boundary[j]].z<.235 else 0
        addface((boundary[k],boundary[j],off+j,off+k),color)
    cent=len(verts);verts.append(Vector((0,.105,.285)))
    for k in range(len(boundary)):addface((off+k,off+(k+1)%len(boundary),cent))
    mesh('SM_Head_Skull',verts,faces,indices=inds)
    remove('SM_Head_Jaw')
    # Neck profile; pale front is a material region, not stacked plates.
    rings=[]
    for z,r,cy in [(0,.112,.055),(.07,.092,.050),(.15,.080,.035),(.24,.085,.025)]:
        rings.append([(r*math.cos(2*math.pi*k/10),cy+r*.85*math.sin(2*math.pi*k/10),z) for k in range(10)])
    neck=ring_solid('SM_Neck',rings,0)
    for p in neck.data.polygons:
        if p.normal.y<-.35:p.material_index=1
    scene()['parameters']=json.dumps(P)
    print('Face built',P)

def wedge(name,points,width,mi=4):
    # Solid angular fin around a side profile.
    peak=max(z for y,z in points)
    v=[(side*(.0005 if z==peak else width/2),y,z) for side in [-1,1] for y,z in points];n=len(points)
    f=[tuple(reversed(range(n))),tuple(range(n,2*n))]
    f.extend((i,(i+1)%n,(i+1)%n+n,i+n) for i in range(n))
    return mesh(name,v,f,mi)

def add_identity():
    for side in [-1,1]:
        label='L' if side<0 else 'R'
        tube('SM_Horn_'+label,[(side*.103,.005,.358),(side*.145,.025,.391),
             (side*.191,.092*P['horn_sweep'],.392),(side*.211,.155*P['horn_sweep'],.420)],
             [.041,.036,.023,.0008],1,6)
        tube('SM_Tooth_'+label,[transform((side*.084,-.192,.253)),transform((side*.083,-.196,.226))], [.009,.0006],1,5)
        c=Vector(transform((side*.043,-.228,.275)))
        mesh('SM_Nostril_'+label,[c+Vector((-.005,0,0)),c+Vector((0,-.007,-.002)),
             c+Vector((.005,0,0)),c+Vector((0,.007,.002)),c+Vector((0,0,-.004))],
             [(0,1,2),(0,2,3),(0,4,1),(1,4,2),(2,4,3),(3,4,0)],3)
        tube('SM_Mouth_'+label,[transform((0,-.236,.239)),transform((side*.078,-.215,.242)),
             transform((side*.105,-.125,.270))], [.0012,.0014,.0006],3,4)
        # Sparse solid overlapping scales follow the temple and back of neck.
        for k,(x,y,z) in enumerate([(.124,.015,.312),(.117,.045,.274),(.090,.070,.223)]):
            v=[(side*(x-.014),y-.025,z+.024),(side*(x+.012),y-.020,z-.018),
               (side*(x+.046),y+.045,z-.012),(side*(x+.007),y+.017,z+.007)]
            mesh('SM_Scale_'+label+str(k),v,[(0,1,3),(1,2,3),(2,0,3),(0,2,1)],4)
    wedge('SM_Crest_Top',[(-.095,.371),(-.035,.445),(.035,.383),(.055,.357)],.052)
    wedge('SM_Crest_BackA',[(.035,.365),(.125,.382),(.100,.308),(.065,.300)],.046)
    wedge('SM_Crest_BackB',[(.072,.312),(.142,.313),(.103,.248),(.060,.242)],.043)
    wedge('SM_Crest_BackC',[(.073,.255),(.135,.248),(.104,.182),(.070,.180)],.040)


def camera(name,location,target,scale=.62):
    data=bpy.data.cameras.new(name);data.type='ORTHO';data.ortho_scale=scale
    o=bpy.data.objects.new(name,data);collection('COL_Review').objects.link(o)
    o.location=location;o.rotation_euler=(Vector(target)-o.location).to_track_quat('-Z','Y').to_euler()
    return o

def setup():
    if SCENE in bpy.data.scenes:raise RuntimeError('Trial scene already exists; use build_face() for targeted edits.')
    # Preserve all current data in a new checkpoint before switching scenes.
    checkpoint=ROOT/'prior-session-preserved.blend'
    if not checkpoint.exists():bpy.ops.wm.save_as_mainfile(filepath=str(checkpoint),copy=True)
    s=bpy.data.scenes.new(SCENE);bpy.context.window.scene=s
    for name in ['COL_Reference','COL_Blockout','COL_Head','COL_Review']:collection(name)
    root=bpy.data.objects.new('EMPTY_NeckAttach',None);collection('COL_Head').objects.link(root)
    s.unit_settings.system='METRIC';s.unit_settings.scale_length=1
    try:s.render.engine='BLENDER_EEVEE'
    except TypeError as e:raise RuntimeError(str(e))
    s.render.resolution_x=800;s.render.resolution_y=800;s.render.resolution_percentage=100
    s.render.image_settings.file_format='PNG';s.render.film_transparent=True
    s.view_settings.view_transform='Standard';s.view_settings.exposure=0;s.view_settings.gamma=1
    world=bpy.data.worlds.new('World_HeadNeutral');world.use_nodes=True;s.world=world
    bg=next(n for n in world.node_tree.nodes if n.type=='BACKGROUND');bg.inputs['Color'].default_value=(.7,.7,.7,1);bg.inputs['Strength'].default_value=.7
    data=bpy.data.lights.new('LGT_UpperLeft','SUN');data.energy=2.0;data.angle=.15
    lamp=bpy.data.objects.new('LGT_UpperLeft',data);collection('COL_Review').objects.link(lamp)
    lamp.rotation_euler=Vector((.6,1,-1.3)).to_track_quat('-Z','Y').to_euler()
    center=(0,-.03,.235)
    camera('CAM_Front',(0,-2,.235),center)
    camera('CAM_Profile',(2,-.03,.235),center)
    camera('CAM_ThreeQuarter',(1.25,-1.8,.34),center)
    camera('CAM_Top',(0,-.03,2.0),center)
    s.camera=s.objects['CAM_ThreeQuarter']
    for screen in bpy.data.screens:
        for area in screen.areas:
            if area.type=='VIEW_3D':
                r=area.spaces.active.region_3d;r.view_location=Vector(center);r.view_distance=.9
                r.view_rotation=Vector((.65,-1,.1)).to_track_quat('Z','Y');r.view_perspective='ORTHO'
    print('New isolated scene ready; prior session preserved.')

def render_view(view,filename):
    s=scene();s.camera=s.objects['CAM_'+view];s.render.filepath=str(ROOT/filename)
    bpy.ops.render.render(write_still=True,scene=s.name)

if __name__=='__main__':
    setup();build_face();add_identity()
