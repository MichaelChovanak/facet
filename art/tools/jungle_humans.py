"""Tailored low-poly outfits for Facet's two jungle player designs.

Coordinates are rest-space metres. Loft sections are (z, cx, cy, half width,
half depth), starting at the front. Each garment is a rigid, closed shell.
Run either subject's model/build.py in a fresh Blender process.
"""
import math
from pathlib import Path
from collections import defaultdict
from math import pi, sin, cos
import bpy
import bmesh
from mathutils import Vector
import facet_blender as fb

TAU = 2*pi
V = Vector
parts = defaultdict(list)


def solid(name, bone, color, xyz, faces):
    # Keep split clothing/gear editable. Combine small same-colour details
    # within a named part to avoid a node for every finger and hair clump.
    block = parts[(bone, name, color)]
    block.append((list(map(tuple, xyz)), list(faces)))


def rings(name, bone, color, rows):
    n = len(rows[0])
    assert all(len(row) == n for row in rows)
    top = (len(rows)-1)*n
    faces = [list(reversed(range(n))), list(range(top, top+n))]
    for k in range(0, top, n):
        for i in range(n):
            j = (i+1) % n
            faces.append((k+i, k+j, k+j+n, k+i+n))
    solid(name, bone, color, [p for row in rows for p in row], faces)


def form(name, bone, color, sections, n=10, shape=None, offset=0, power=1):
    def signed(q):
        return math.copysign(abs(q)**power, q)
    rows = []
    for k,(z,x,y,w,d) in enumerate(sections):
        row = []
        for i in range(n):
            a = (i+offset)*TAU/n
            u,t = signed(sin(a)), -signed(cos(a))
            pt = V((x+w*u, y+d*t, z))
            row.append(pt if shape is None else shape(pt,k,u,t,a))
        rows.append(row)
    rings(name,bone,color,rows)


def sweep(name, bone, color, path, widths, axis=(1,0,0), n=7, phase=0):
    """Widths are half extents along the chosen axis and across it."""
    path = list(map(V,path))
    rows = []
    for i,(p,r) in enumerate(zip(path,widths,strict=True)):
        z = (path[min(i+1,len(path)-1)]-path[max(i-1,0)]).normalized()
        y = z.cross(V(axis)).normalized()
        x = y.cross(z)
        assert x.length > .98, name
        a,b = r if isinstance(r,tuple) else (r,r)
        rows.append([p+x*(a*cos(TAU*j/n+phase))+y*(b*sin(TAU*j/n+phase)) for j in range(n)])
    rings(name,bone,color,rows)


def jewel(name,bone,color,p,r,rot=(0,0,0),n=8):
    from mathutils import Euler
    m = Euler(rot).to_matrix()
    rows = []
    for k,(z,f) in enumerate([(-.96,.33),(-.48,.89),(.22,1),(.82,.64),(.99,.24)]):
        rows.append([V(p)+m@V((r[0]*f*cos(a),r[1]*f*sin(a),r[2]*z))
                     for a in (TAU*(j+.22*(k%2))/n for j in range(n))])
    rings(name,bone,color,rows)


def plate(name,bone,color,outline,back,peak=None):
    """Folded planar piece with thickness. Outline follows its perimeter."""
    verts = list(map(V,outline))
    n = len(verts)
    faces = [(i,(i+1)%n,(i+1)%n+n,i+n) for i in range(n)]
    verts += [v+V(back) for v in verts]
    if peak is not None:
        verts.extend([V(peak),V(peak)+V(back)])
        for i in range(n):
            faces.extend([((i+1)%n,i,2*n),(i+n,(i+1)%n+n,2*n+1)])
    else:
        faces.extend([list(reversed(range(n))),list(range(n,2*n))])
    solid(name,bone,color,verts,faces)


def ribbon(name,bone,color,sections,thickness):
    rows=[]
    for a,b in sections:
        rows.append([a,b,V(b)+V(thickness),V(a)+V(thickness)])
    rings(name,bone,color,rows)


def realize(rig, mats):
    for (bone,name,color),blocks in parts.items():
        vertices, faces = [], []
        for pts,polys in blocks:
            base=len(vertices)
            vertices.extend(pts)
            faces.extend([tuple(base+i for i in f) for f in polys])
        objname = f"{bone}-{name}"
        mesh = bpy.data.meshes.new(objname)
        mesh.from_pydata(vertices,[],faces)
        bm=bmesh.new()
        bm.from_mesh(mesh)
        bmesh.ops.recalc_face_normals(bm,faces=list(bm.faces))
        bmesh.ops.triangulate(bm,faces=list(bm.faces),quad_method='BEAUTY',ngon_method='BEAUTY')
        bm.normal_update()
        assert all(e.is_manifold and e.is_contiguous for e in bm.edges),objname
        assert all(f.calc_area()>1e-10 for f in bm.faces), objname
        assert all(v.link_faces for v in bm.verts),objname
        bm.to_mesh(mesh)
        bm.free()
        mesh.update()
        mesh.materials.append(mats[color])
        ob=bpy.data.objects.new(objname,mesh)
        bpy.context.scene.collection.objects.link(ob)
        fb.attach(ob,rig,bone)


def skeleton(g):
    bones = list(fb.HUMANOID[:3])
    for side,s in [('L',1),('R',-1)]:
        shoulder,elbow,wrist,knuckles = arm_landmarks(g,s)
        hip,knee,ankle = leg_landmarks(g,s)
        for label,a,b,parent in [
                ('upper_arm',shoulder,elbow,'torso'),('forearm',elbow,wrist,'upper_arm.'+side),
                ('hand',wrist,knuckles,'forearm.'+side),('thigh',hip,knee,'pelvis'),
                ('shin',knee,ankle,'thigh.'+side),('foot',ankle,(s*.158,-.185,.045),'shin.'+side)]:
            bones.append((label+'.'+side,tuple(a),tuple(b),parent))
    return bones


def arm_landmarks(g,s):
    shoulder = V((s*(.263 if g else .237),0,1.483))
    elbow = shoulder+V((s*.205,.048,-1)).normalized()*.30
    wrist = elbow+V((s*.243,-.246,-1)).normalized()*.25
    knuckles = wrist + V((s*.01,-.026,-.103))
    return shoulder,elbow,wrist,knuckles


def leg_landmarks(g,s):
    return V((s*.107,0,.955)), V((s*.143,-.012,.49)), V((s*.157,.005,.098))


def arms(g,s,side):
    sh,el,wr,kn = arm_landmarks(g,s)
    upper,lower,hand = [b+'.'+side for b in ['upper_arm','forearm','hand']]
    w=1.12 if g else 1.0
    def tube(name,bone,col,a,b,station,n=9):
        sweep(name,bone,col,[a.lerp(b,t) for t,r in station],
              [(w*r,w*r*1.06) for t,r in station],n=n)
    tube('mesh',upper,'skin',sh,el,[(.32 if g else -.13,.037),(.4 if g else -.048,.063),
        (.46 if g else .13,.075),(.53 if g else .32,.074),(.59,.067),(.86,.053),(1,.052),(1.094,.034)])
    tube('mesh',lower,'skin',el,wr,[(-.16,.031),(-.042,.052),(.155,.064),(.35,.067),(.73,.049),(1.06,.038)])
    if g:
        # Keep the cap under the mantle when the shoulder rotates.
        tube('sleeve',upper,'linen',sh,el,[(.028,.043),(.16,.061),(.41,.087),(.59,.102),(.63,.091)],8)
        jewel('shoulder-lining','torso','linen',sh+V((-s*.034,0,-.063)),(.091,.084,.085),n=7)
        tube('sun-cuff',lower,'accent',el,wr,[(.43,.071),(.48,.077),(.91,.059),(.94,.053)],8)
    elif s<0:
        tube('wrap',lower,'accent',el,wr,[(.26,.069),(.44,.073),(.82,.061),(.96,.056),(.97,.048)],8)
        p=el.lerp(wr,.43)
        sweep('fold',lower,'accent',[p+V((.01,.012,.06)),p+V((.008,.009,.041)),p+V((-.012,-.015,-.052))],
              [(.079,.082),(.086,.087),(.079,.08)],n=8,phase=.31)
    else:
        tube('band',lower,'leather',el,wr,[(.58,.063),(.62,.066),(.87,.057),(.90,.051)],8)
    # A soft curl in the group of fingers and a separate opposing thumb.
    palm=wr+V((.006*s,-.011,-.063))
    sweep('mesh',hand,'skin',[wr+V((0,0,.021)),wr,palm,kn],
          [(.033*w,.034*w),(.041*w,.042*w),(.053*w,.061*w),(.048*w,.06*w)], n=8)
    for i in range(4):
        q=(i-1.5)*.028*w
        root=kn+V((s*(-q*.33),q,.016+(.006 if i==3 else 0)))
        height=[.073,.082,.075,.057][i]*w
        vec=V((-.012*s,-.006,-height*.58))
        end=root+V((-.034*s,-.02,-height))
        sweep('mesh',hand,'skin',[root,root+vec,end,end+V((-.009*s,-.004,.0005))],
              [(.022*w,.016*w),(.019*w,.0155*w),(.013*w,.012*w),(.009*w,.009*w)],axis=(0,1,0),n=6)
    sweep('mesh',hand,'skin',[palm+V((-.014*s,-.022,.031)),palm+V((-.033*s,-.055,.01)),
                              palm+V((-.048*s,-.077,-.029)),palm+V((-.045*s,-.078,-.046))],
          [.027*w,.028*w,.022*w,.013*w],n=7)

def legs(g,s,side):
    thigh,shin,foot = [b+'.'+side for b in ('thigh','shin','foot')]
    hip,knee,ank = leg_landmarks(g,s)
    if g:
        form('shorts',thigh,'leather',[
            (.552,.144*s,-.012,.122,.116),(.588,.151*s,-.012,.139,.14),
            (.79,.119*s,.005,.128,.151),(.951,.103*s,.008,.114,.132),(.99,.105*s,0,.081,.107)],
            n=9,power=.83,offset=.5)
        form('mesh',thigh,'skin',[(.438,.142*s,-.012,.055,.052),(.5,.143*s,-.017,.084,.083),
                                  (.645,.134*s,0,.093,.089)],n=8)
    else:
        def dart(p,k,u,t,a):
            p.z += (.033*s*u-.018*t) if k==2 else .015*u*s if k==1 else 0
            if k==2 and s*u>0: p.x+=.018*u
            return p
        form('trousers',thigh,'teal',[
            (.434,.143*s,0,.077,.088),(.489,.148*s,-.018,.117,.129),
            (.59,.157*s,-.018,.143,.164),(.789,.122*s,.008,.132,.155),
            (.951,.105*s,0,.113,.143),(.989,.095*s,0,.092,.131)],
            n=9,power=.88,shape=dart)
        form('trousers',shin,'teal',[(.346,.15*s,.001,.079,.077),(.406,.151*s,.004,.086,.092),
             (.488,.147*s,-.012,.116,.128),(.543,.143*s,-.008,.107,.114)],n=9)
        form('hem',shin,'teal',[(.317,.15*s,.005,.078,.076),(.329,.15*s,.005,.083,.081),
                                  (.38,.15*s,.006,.089,.086)],n=8,power=.86)
    calf=[(.098,.157*s,.002,.051,.05),(.191,.156*s,.009,.054,.061)]
    if g:
        calf.extend([(.316,.16*s,.022,.077,.084),(.382,.16*s,.018,.082,.091),(.463,.145*s,-.005,.069,.078),
                     (.507,.143*s,-.013,.083,.082),(.548,.14*s,-.005,.061,.061)])
    else:
        calf.extend([(.292,.153*s,.009,.067,.068),(.347,.151*s,.006,.068,.068)])
    form('mesh',shin,'skin',calf,n=9)
    def toe(p,k,u,t,a):
        p.x+=s*(.012-.021*t)
        if k==4: p.z+=.016*t
        if k==5: p.z-=.018*u*s
        return p
    x=ank.x
    form('mesh',foot,'leather',[(.006,x,-.073,.082,.158),(.048,x,-.076,.084,.159),
         (.077,x,-.071,.083,.151),(.104,x,-.037,.076,.114),(.144,x,-.001,.066,.084),
         (.208 if g else .19,x,.004,.063 if g else .077,.066 if g else .086)],n=10,offset=.5,power=.64,shape=toe)
    form('sole',foot,'ink',[(0,x,-.077,.084,.16),(.026,x,-.077,.087,.163),
                              (.04,x,-.077,.085,.16)],n=10,offset=.5,power=.64,shape=toe)
    if g:
        form('top',shin,'accent',[(.177,x+.009*s,0,.093,.103),(.19,x+.009*s,0,.098,.105),
                                  (.254,x+.009*s,.006,.102,.105),(.263,x+.009*s,.007,.098,.101)],n=9,power=.76)


def body(g):
    T,P='torso','pelvis'
    form('mesh',P,'leather' if g else 'teal',[(.826,0,.008,.192,.111),(.905,0,0,.217,.146),
                                               (1.048,0,0,.177,.124),(1.087,0,0,.157,.11)],12)
    form('neck',T,'skin',[(1.429,0,.01,.128,.106),(1.55,0,.008,.086,.079),
                         (1.665,0,.014,.083,.082)],10)
    broad=1.11 if g else 1
    def fit(pt,k,u,t,a):
        pt.x*=broad
        if k==4: pt.z-=.039*abs(u)
        if k==5: pt.z+=.069*min(0,t)*(1-abs(u))
        return pt
    form('mesh',T,'linen',[(1.008,0,0,.157,.109),(1.142,0,.002,.159,.112),
                           (1.267,0,.002,.18,.125),(1.373,0,-.013,.206,.146),
                           (1.512,0,0,.232,.119),(1.548,0,0,.104,.099)],
         12,shape=fit,power=.91)
    def bias(pt,k,u,t,a):
        if k==0:
            pt.z+=(.018*abs(u)+.016*t if g else .064*u+.014*t)
            if not g: pt.x-=.011
        return pt
    form('tunic',P,'linen',[(.904 if g else .939,0,0,.265 if g else .252,.19),
                             (1.038,0,0,.201*broad,.148),(1.117,0,0,.165*broad,.128)],
         n=12,shape=bias,power=.79)
    form('belt',P,'leather',[(1.032,0,0,.207*broad,.152),(1.042,0,0,.208*broad,.155),
                               (1.126,0,0,.182*broad,.137)],12,power=.92)
    if g:
        for side in [-1,1]:
            bars=[]
            for x,y,z,d in [(-.146,.186,.981,.003),(-.027,.16,1.147,.003),(.077,.171,1.30,-.007),
                             (.126,.151,1.395,-.003),(.158,.088,1.456,-.003)]:
                bars.append(((x-.026,side*(y+.005-d),z+.018),(x+.026,side*(y-.007+d),z-.018)))
            ribbon('sling',T,'accent',bars,(0,-side*.022,0))
        ribbon('hip-loop',P,'accent',[
            ((-.123,.18,.976),(-.165,.171,1.015)),
            ((-.2,.15,.933),(-.23,.124,.991)),
            ((-.267,.032,.927),(-.256,.036,.987)),
            ((-.246,-.093,.926),(-.225,-.107,.98)),
            ((-.227,-.154,.929),(-.213,-.163,.972))],(.017,-.009,-.008))
        form('seed-basket',P,'accent',[(.79,-.184,-.178,.073,.063),(.824,-.192,-.186,.106,.082),
                 (.93,-.193,-.181,.128,.102),(.981,-.191,-.174,.102,.084),(1.001,-.184,-.169,.094,.079)],
             n=9,power=.79)
        form('basket-rim',P,'accent',[(.967,-.19,-.174,.105,.087),(.99,-.19,-.174,.111,.091),
                  (1.008,-.187,-.171,.105,.086)],9,power=.79)
        form('basket-opening',P,'leather',[(1.004,-.185,-.174,.081,.063),
                                          (1.01,-.185,-.174,.084,.066)],9,power=.8)
    else:
        # A folded panel continues the diagonal wrap onto the back.
        ribbon('back-fold',T,'linen',[
            ((.143,.071,1.192),(.113,.097,1.153)),
            ((.085,.114,1.284),(.032,.121,1.204)),
            ((0,.139,1.359),(-.056,.127,1.29)),
            ((-.102,.123,1.465),(-.166,.099,1.39)),
            ((-.15,.078,1.505),(-.192,.06,1.443))],(0,-.032,0))
        ribbon('cross-fold',T,'linen',[
            ((-.149,-.062,1.207),(-.131,-.083,1.15)),
            ((-.115,-.109,1.252),(-.051,-.122,1.18)),
            ((-.037,-.169,1.35),(.044,-.148,1.265)),
            ((.044,-.166,1.417),(.119,-.156,1.339)),
            ((.131,-.115,1.502),(.174,-.118,1.408)),
            ((.154,-.045,1.517),(.192,-.054,1.459))],(0,.037,0))
        form('pouch',P,'leather',[(.913,-.176,-.151,.058,.044),(.928,-.177,-.155,.079,.054),
                      (1.022,-.151,-.146,.081,.049),(1.053,-.147,-.144,.066,.043)],8,power=.55,offset=.5)
        plate('pouch-flap',P,'leather',[(-.225,-.202,1.032),(-.211,-.214,.983),(-.168,-.222,.964),
                      (-.091,-.204,.994),(-.082,-.192,1.048),(-.145,-.196,1.065)],(0,.028,0),(-.157,-.227,1.014))


def scarf():
    T='torso'
    def fold(pt,k,u,t,a):
        pt.z+=u*(.014 if k<2 else -.019)+min(t,0)*(.102 if k==0 else .047)*(1-abs(u-.22)*.64)
        return pt
    form('scarf',T,'accent',[(1.496,0,0,.169,.182),(1.532,0,0,.18,.182),
         (1.574,.003,.005,.177,.152),(1.601,0,.008,.153,.135),
         (1.589,0,.008,.125,.112),(1.535,0,.008,.109,.095)],12,shape=fold)
    jewel('knot',T,'accent',(-.158,.061,1.531),(.076,.075,.077),(.42,.2,.3),7)
    plate('petals',T,'accent',[(-.154,.052,1.536),(-.225,.045,1.611),(-.315,.077,1.652),
                    (-.482,.104,1.613),(-.329,.1,1.527),(-.233,.06,1.512)],
          (0,.037,.002),(-.293,.01,1.574))
    plate('petals',T,'accent',[(-.17,.093,1.537),(-.283,.113,1.532),(-.403,.131,1.477),
                    (-.519,.175,1.347),(-.32,.142,1.373),(-.227,.099,1.45)],
          (0,.036,.01),(-.334,.072,1.462))


def canopy():
    T,H='torso','head'
    # Overlapping leaves with a central fold and a scalloped outline.
    for j in range(8):
        a=TAU*(j+.5)/8
        def point(delta,r,z):
            angle = a+delta
            return V((r*sin(angle)*(1+.137*abs(sin(a))**3),-r*.735*cos(angle),z))
        z=1.333+.065*abs(sin(a))-.009*(j%2)
        profile=[(-.46,.112,1.566),(-.42,.27,1.511),(-.355,.368,z+.054),
                 (0,.403,z-.02),(.355,.37,z+.05),(.441,.273,1.516),(.47,.116,1.566)]
        outline=[point(t,r,h) for t,r,h in profile]
        plate('mantle',T,'leaf',outline,(-.014*sin(a),.016*cos(a),-.019),point(-.018,.327,1.51))
    form('collar',T,'leaf',[(1.494,0,0,.207,.169),(1.54,0,0,.167,.126),
                             (1.569,0,0,.114,.099)],12)
    # Double-surface, low conical brim. Angular folds and inset V cuts.
    def brim(p,k,u,t,a):
        i=round(a*28/TAU)
        if k in (2,3):
            notch=i in (3,10,19,25)
            factor=.845 if notch else 1.0
            p.x*=factor
            p.y*=factor*(1-.17*max(0,-t)**3)
            p.z+=.091*max(0,-t)**4+.012*sin(3*a)+.007*cos(5*a)+(.046 if notch else 0)
        if k in (1,4):
            p.z+=.044*max(0,-t)**4+.006*cos(7*a)
        return p
    form('rain-hat',H,'accent',[(1.88,0,.01,.105,.102),(1.816,0,.01,.274,.239),
                      (1.73,0,.01,.439,.372),(1.75,0,.01,.437,.369),
                      (1.837,0,.01,.272,.239),(1.89,0,.01,.152,.145),
                      (1.965,0,.016,.105,.103),(1.975,0,.016,.096,.094)],28,shape=brim)
    form('hatband',H,'leather',[(1.88,0,.01,.173,.158),(1.89,0,.011,.158,.153),
                                    (1.923,0,.012,.14,.133)],14)


def face(g):
    H='head'
    w=1.10 if g else 1
    # Face anatomy uses individually cut horizontal sections. Flatten the front
    # enough to support two almond-shaped eye inlays on the same cheek planes.
    spec=[(1.591,.047,-.104,.046),(1.61,.076,-.127,.078),
          (1.655,.106,-.133,.114),(1.705,.124,-.132,.14),
          (1.746,.126,-.129,.144),(1.789,.127,-.132,.14),
          (1.835,.117,-.111,.127),(1.868,.087,-.07,.099),(1.88,.04,-.034,.067)]
    rows=[]
    for z,x,front,back in spec:
        if g and z<1.68:
            x*=1.12 if z<1.62 else 1.06
            z-=.011
        if not g and z<1.68:
            x*=.84 if z<1.62 else .96
            z+=.005
        rows.append([(w*x*u,front+(back-front)*d,z) for u,d in
                     [(0,0),(.455,.021),(.783,.103),(.963,.263),(1,.46),
                      (.916,.73),(.657,.903),(.328,.987),(0,1),
                      (-.328,.987),(-.657,.903),(-.916,.73),(-1,.46),
                      (-.963,.263),(-.783,.103),(-.455,.021)]])
    rings('mesh',H,'skin',rows)
    for s in (-1,1):
        jewel('ears',H,'skin',(s*w*.125,-.003,1.686),(.032,.025,.044),(.25,s*.36,0),7)
        # Thin backed relief for the white, iris and upper lash line.
        def eye_patch(name,points,color,depth,bevel=0):
            def pos(x,z):
                x*=w
                y=-.135+max(0,abs(x)/w-.041)*.392+depth
                return (s*x,y,z)
            pts=[pos(x,z) for x,z in points]
            if bevel:
                peak=V(pos(sum(p[0] for p in points)/len(points),sum(p[1] for p in points)/len(points)))
                peak.y-=bevel
            else: peak=None
            plate(name,H,color,pts,(0,.014,0),peak)
        f=.88 if g else 1.04
        def eye(name,poly,c,off,b=0):
            eye_patch(name,[(x,1.727+(z-1.727)*f+(.0 if g else .003)*(x-.04)/.035)
                            for x,z in poly],c,off,b)
        eye('eyes',[(.020,1.721),(.031,1.74),(.05,1.747),(.068,1.744),(.084,1.731),
              (.071,1.716),(.049,1.711),(.031,1.714)],'linen',-.001,.002)
        eye('features',[(.031,1.732),(.036,1.742),(.05,1.746),(.062,1.739),
              (.065,1.726),(.059,1.714),(.042,1.713),(.034,1.717)],'ink',-.006,.002)
        eye('features',[(.019,1.72),(.029,1.743),(.05,1.752),(.071,1.749),
                 (.091 if not g else .085,1.742),(.082,1.73),(.066,1.741),
                 (.05,1.744),(.033,1.737)],'ink',-.0075)
        eye('eyes',[(.036,1.735),(.039,1.741),(.044,1.74),(.044,1.734),(.04,1.732)],'linen',-.011)
        eye('features',[(.016,1.758 if g else 1.76),(.019,1.782 if g else 1.772),(.054,1.792 if g else 1.786),(.071,1.785),
              (.089,1.771),(.06,1.774),(.04,1.768)],'ink',-.005,.002)
    # Nose and simple upturned mouth.
    rings('nose',H,'skin',[
        [(-.017,-.13,1.679),(0,-.148,1.674),(.017,-.13,1.679),(0,-.116,1.682)],
        [(-.025,-.136,1.69),(0,-.162,1.688),(.025,-.136,1.69),(0,-.115,1.695)],
        [(-.01,-.128,1.739),(0,-.136,1.741),(.01,-.128,1.739),(0,-.118,1.736)]])
    sweep('features',H,'ink',[(x*w*(.99 if g else .86),-.1342+abs(x)*.066,
                                z-(.009 if g else -.003)+(.006 if g and x<-.04 else 0)) for x,z in
         [(-.055,1.661),(-.043,1.652),(-.019,1.646),(.012,1.645),(.038,1.65),(.052,1.658)]],
        [.001,.0027,.003,.003,.0025,.001],axis=(0,0,1),n=5)


def hair(g):
    H='head'
    def cap(p,k,u,t,a):
        if k<2:
            p.z+=(.16 if k==0 else .111)*max(.0,-t)**2.0-.055*max(0,t)
        return p
    form('hair',H,'ink',[(1.643,0,.019,.131,.15),(1.704,0,.017,.146,.157),
          (1.829,0,.005,.152,.155),(1.886,0,.017,.112,.115),(1.906,0,.014,.054,.064)],
          14,shape=cap)
    for s in [-1,1]:
        jewel('hair',H,'ink',(s*.123,-.056,1.782),(.034,.063,.083),(-.24,s*.18,0),6)
        if g:
            for j in range(4):
                a=.54+j*.49
                p=V((s*.111*cos(a),.125*sin(a),1.739))
                sweep('hair',H,'ink',[p,p+V((s*.024,.016,-.048)),p+V((s*.062*cos(a),.074*sin(a),-.09+.018*(j%2)))],
                      [(.047,.053),(.051,.044),.004],axis=(1,0,0),n=6)
            sweep('hair',H,'ink',[(s*.015,-.09,1.837),(s*.08,-.105,1.808),(s*.126,-.071,1.75)],
                   [(.042,.036),(.043,.041),(.018,.023)],axis=(0,1,0),n=6)
        else:
            sweep('locks',H,'ink',[(s*.013,-.118,1.84),(s*.064,-.118,1.839),
                (s*.139,-.084,1.779),(s*.123,-.093,1.704),(s*.171,-.086,1.652),(s*.145,-.101,1.603)],
                [(.018,.026),(.043,.053),(.047,.044),(.023,.022),(.018,.022),(.003,.002)],
                axis=(0,1,0),n=6)
    if not g:
        sweep('tie',H,'accent',[(0,.073,1.842),(-.017,.128,1.886),(-.036,.168,1.915)],
                [.086,.096,.082],n=10)
        for i,(x,y,z,rx,ry,rz) in enumerate([
                (-.068,.26,1.887,.147,.141,.142),(-.107,.233,1.964,.094,.095,.094),
                (.021,.268,1.949,.094,.094,.094),(.065,.322,1.874,.103,.099,.102),
                (-.16,.29,1.898,.093,.111,.094),(-.122,.365,1.848,.113,.097,.095),
                (-.005,.38,1.806,.106,.114,.115),(-.096,.375,1.752,.097,.086,.109),
                (-.203,.333,1.805,.096,.086,.098)]):
            jewel('puff',H,'ink',(x,y,z),(rx,ry,rz),(.26+i*.13,.36+i*.57,.19*i),6)
    else:
        for s in [-1,1]:
            for j in range(3):
                x=s*(.041+.034*j)
                sweep('hair',H,'ink',[(x,.102,1.742),(x,.127,1.676),(x*1.24,.139,1.626+.013*j)],
                      [.048,.045,.006],n=6)


def build(script):
    name,out=fb.subject_paths(script)
    assert name in ('coral-runner','canopy-gatherer')
    g = name=='canopy-gatherer'
    draft = '--draft' in fb.main_args()
    if draft:
        out=Path(script).resolve().parents[3]/'.tools'/'jungle-player'/'studies'/name
        out.mkdir(exist_ok=True,parents=True)
    else:
        if any((out/f'{name}.{ext}').exists() for ext in ['blend','glb']):
            raise FileExistsError('Review files exist. Use -- --draft for a scratch build or use a fresh output directory.')
    parts.clear()
    fb.reset()
    scene=bpy.context.scene
    scene.name=name
    scene.render.image_settings.file_format='PNG'
    palette={'skin':'#C87B46' if g else '#B9693F','linen':'#FFE6AE' if g else '#FFEAC1',
             'leather':'#583B30','ink':'#31201E','accent':'#FFB334' if g else '#F34B38',
             **({'leaf':'#328451'} if g else {'teal':'#20484B'})}
    mats={key:fb.material(key,c) for key,c in palette.items()}
    rig=fb.armature(name+'-rig',skeleton(g))
    for side,s in [('L',1),('R',-1)]:
        arms(g,s,side)
        legs(g,s,side)
    body(g)
    face(g)
    hair(g)
    if g: canopy()
    else: scarf()
    realize(rig,mats)
    bpy.context.view_layer.update()
    count=fb.triangles()
    print(name, count, 'triangles',len(parts),'rigid objects',len(mats),'materials',flush=True)
    assert 0<count<=20000 and len(rig.data.bones)==15
    rig.data.display_type='STICK'
    for area in bpy.context.screen.areas:
        if area.type=='VIEW_3D':
            sp=area.spaces.active
            sp.region_3d.view_location=(0,0,1.02)
            sp.region_3d.view_distance=3.25
            sp.region_3d.view_rotation=V((-.39,1,-.1)).to_track_quat('-Z','Y')
            sp.region_3d.view_perspective='ORTHO'
            sp.shading.color_type='MATERIAL'
            sp.overlay.show_overlays=False
    bpy.ops.object.select_all(action='DESELECT')
    bpy.context.preferences.filepaths.file_preview_type='NONE'
    bpy.context.preferences.filepaths.save_version=0
    fb.save(out/f'{name}.blend')
    fb.export(out/f'{name}.glb')
    scene.display.shading.show_specular_highlight=False
    fb.previews(out,name)
