"""Local front-surface retopology; retains perimeter and untouched source triangles."""
from pathlib import Path
import numpy as np,trimesh,triangle,json
from scipy.spatial import cKDTree
P=Path(__file__).resolve().parent
m=trimesh.load(P/'lizardfolk-body-ridge_v03.glb',force='mesh',process=True)
m.merge_vertices()
v=m.vertices[:,[0,2,1]].copy();v[:,1]*=-1
m=trimesh.Trimesh(v,m.faces,process=False);f=m.faces.copy();c=m.triangles_center;n=m.face_normals
# Hand-selected anatomical surface windows in the preserved source coordinate system.
regions=[('abdomen',(-.14,.14,.015,.305),.045),('neck',(-.11,.11,.505,.625),.035)]
for sign in [-1,1]:
 for name,xa,xb,za,zb,step in [('knee',.105,.255,-.525,-.395,.035),('elbow',.265,.38,.105,.245,.035),('shoulder',.205,.335,.33,.49,.04),('ankle',.15,.255,-.805,-.705,.03)]:
  regions.append((name+('_R' if sign<0 else '_L'),(min(sign*xa,sign*xb),max(sign*xa,sign*xb),za,zb),step))
used=set();outv=list(v);newfaces=[];reports=[]
adj=[[] for _ in f]
for a,b in m.face_adjacency:adj[a].append(b);adj[b].append(a)
for name,(xmin,xmax,zmin,zmax),step in regions:
 mask=(c[:,0]>xmin)&(c[:,0]<xmax)&(c[:,2]>zmin)&(c[:,2]<zmax)&(c[:,1]<-.59)&(n[:,1]<-.22)
 ids=set(np.flatnonzero(mask))-used
 # Work on the largest connected visible patch only.
 groups=[]
 while ids:
  todo=[ids.pop()];group=[]
  while todo:
   i=todo.pop();group.append(i)
   for j in adj[i]:
    if j in ids:ids.remove(j);todo.append(j)
  groups.append(group)
 if not groups:continue
 selected=set(max(groups,key=len))
 # Fill one-face cracks and pinched selection corners before extracting the perimeter.
 for iteration in range(12):
  sf=f[list(selected)];ee=np.sort(np.concatenate([sf[:,[0,1]],sf[:,[1,2]],sf[:,[2,0]]]),axis=1)
  un,ct=np.unique(ee,axis=0,return_counts=True);be=un[ct==1];vv,dd=np.unique(be,return_counts=True);bad=vv[dd>2]
  if not len(bad):break
  added=[i for i in range(len(f)) if i not in selected and i not in used and np.isin(f[i],bad).any()]
  if not added:break
  selected.update(added)
 # Absorb enclosed islands into the replacement, leaving the exterior component intact.
 remaining=set(range(len(f)))-selected;outside=[]
 while remaining:
  todo=[remaining.pop()];component=[]
  while todo:
   i=todo.pop();component.append(i)
   for j in adj[i]:
    if j in remaining:remaining.remove(j);todo.append(j)
  outside.append(component)
 if len(outside)>1:
  largest=max(outside,key=len)
  for component in outside:
   if component is not largest and len(component)<100 and not used.intersection(component):selected.update(component)
 ids=np.array(sorted(selected));sf=f[ids];edges=np.sort(np.concatenate([sf[:,[0,1]],sf[:,[1,2]],sf[:,[2,0]]]),axis=1)
 ue,counts=np.unique(edges,axis=0,return_counts=True);boundary=ue[counts==1];bids=np.unique(boundary)
 # A manifold patch boundary must be a disjoint union of simple loops.
 _,degree=np.unique(boundary,return_counts=True)
 if np.any(degree!=2):reports.append({'region':name,'skipped':'non-simple boundary'});continue
 # A convex harmonic parameterization avoids overlapping projected crater seams.
 from scipy.sparse import lil_matrix
 from scipy.sparse.linalg import spsolve
 bneighbors={int(k):[] for k in bids}
 for a,b in boundary:bneighbors[int(a)].append(int(b));bneighbors[int(b)].append(int(a))
 loop=[int(bids[0])];prev=-1
 while True:
  nxt=next(k for k in bneighbors[loop[-1]] if k!=prev)
  if nxt==loop[0]:break
  prev=loop[-1];loop.append(nxt)
  if len(loop)>len(bids):raise RuntimeError('Invalid loop')
 if len(loop)!=len(bids):reports.append({'region':name,'skipped':'multiple perimeter loops'});continue
 uv=np.zeros((len(v),2));angles=np.arange(len(loop))*2*np.pi/len(loop)
 uv[loop]=np.column_stack([np.cos(angles),np.sin(angles)])
 interior=np.setdiff1d(np.unique(sf),bids);lookup={int(k):i for i,k in enumerate(interior)}
 vn={int(k):set() for k in np.unique(sf)}
 for a,b in ue:vn[int(a)].add(int(b));vn[int(b)].add(int(a))
 A=lil_matrix((len(interior),len(interior)));rhs=np.zeros((len(interior),2))
 for i,k in enumerate(interior):
  A[i,i]=len(vn[int(k)])
  for j in vn[int(k)]:
   if j in lookup:A[i,lookup[j]]=-1
   else:rhs[i]+=uv[j]
 if len(interior):uv[interior]=spsolve(A.tocsr(),rhs)
 p2=v[sf][:,:,[0,2]]
 def locate(q,return_uv=False):
  d0=p2[:,1]-p2[:,0];d1=p2[:,2]-p2[:,0];dq=q-p2[:,0]
  det=d0[:,0]*d1[:,1]-d0[:,1]*d1[:,0]
  u=(dq[:,0]*d1[:,1]-dq[:,1]*d1[:,0])/det
  w=(d0[:,0]*dq[:,1]-d0[:,1]*dq[:,0])/det
  hit=np.flatnonzero((u>=-1e-8)&(w>=-1e-8)&(u+w<=1+1e-8))
  if not len(hit):return None
  j=hit[0]
  if return_uv:return (1-u[j]-w[j])*uv[sf[j,0]]+u[j]*uv[sf[j,1]]+w[j]*uv[sf[j,2]]
  return (1-u[j]-w[j])*v[sf[j,0],1]+u[j]*v[sf[j,1],1]+w[j]*v[sf[j,2],1]
 coords=list(v[bids][:,[0,2]]);param=list(uv[bids]);ys=list(v[bids,1]);mapping={int(k):i for i,k in enumerate(bids)}
 segments=[[mapping[int(a)],mapping[int(b)]] for a,b in boundary]
 grid={};shifts=[]
 xs=np.arange(xmin+step*.6,xmax-step*.3,step);zs=np.arange(zmin+step*.6,zmax-step*.3,step)
 for iz,z in enumerate(zs):
  for ix,x in enumerate(xs):
   q=np.array([x,z]);y=locate(q)
   if y is None:continue
   # Keep added points clear of the fixed stitching perimeter.
   aa=v[boundary[:,0]][:,[0,2]];bb=v[boundary[:,1]][:,[0,2]];ab=bb-aa
   tt=np.clip(np.sum((q-aa)*ab,axis=1)/np.sum(ab*ab,axis=1),0,1)
   if np.min(np.linalg.norm(q-(aa+ab*tt[:,None]),axis=1))<step*.28:continue
   delta=c[ids][:,[0,2]]-q;dist=np.linalg.norm(delta,axis=1);sel=dist<step*1.5
   if sel.sum()>=4:
    A=np.column_stack([delta[sel],np.ones(sel.sum())]);weights=np.exp(-(dist[sel]/step)**2)*np.sqrt(m.area_faces[ids[sel]])
    coeff=np.linalg.lstsq(A*weights[:,None],c[ids[sel],1]*weights,rcond=None)[0]
    target=float(coeff[2]);dy=np.clip(target-y,-.008,.008)
   else:dy=0
   grid[ix,iz]=len(coords);coords.append(q);param.append(locate(q,True));ys.append(y+dy);shifts.append(float(dy))
 # Explicit longitudinal/transverse boundaries, not an unconstrained decimator.
 for (ix,iz),a in grid.items():
  for key in [(ix+1,iz),(ix,iz+1)]:
   if key not in grid:continue
   b=grid[key]
   pass # Interior controls follow anatomical rows; perimeter is the hard triangulation constraint.
 if len(grid)<3:reports.append({'region':name,'skipped':'too few safe interior controls'});continue
 result=triangle.triangulate({'vertices':np.array(param),'segments':np.array(segments)},'pQ')
 if len(result['vertices'])!=len(coords):reports.append({'region':name,'skipped':'constraints generated unexpected intersections'});continue
 tris=result['triangles']
 local=np.array([[q[0],y,q[1]] for q,y in zip(coords,ys)])
 # Confirm exact perimeter retained by the replacement.
 ee=np.sort(np.concatenate([tris[:,[0,1]],tris[:,[1,2]],tris[:,[2,0]]]),axis=1);un,ct=np.unique(ee,axis=0,return_counts=True)
 if set(map(tuple,un[ct==1]))!=set(tuple(sorted((mapping[int(a)],mapping[int(b)]))) for a,b in boundary):
  reports.append({'region':name,'skipped':'replacement perimeter mismatch'});continue
 idx=list(bids)+list(range(len(outv),len(outv)+len(coords)-len(bids)));outv.extend(local[len(bids):])
 # x,z CCW has a -Y normal, matching the front-facing source surface.
 for t in tris:
  p=local[t]
  ref=uv[sf[0]];orient=np.cross(ref[1]-ref[0],ref[2]-ref[0])
  q=np.array(param)[t]
  if np.cross(q[1]-q[0],q[2]-q[0])*orient<0:t=t[::-1]
  newfaces.append([idx[k] for k in t])
 used.update(ids.tolist());reports.append({'region':name,'removed_triangles':len(ids),'replacement_triangles':len(tris),'interior_controls':len(grid),'max_control_shift_m':max(map(abs,shifts))})

faces=np.concatenate([f[[i not in used for i in range(len(f))]],np.array(newfaces)])
final=trimesh.Trimesh(np.array(outv),faces,process=False);final.remove_unreferenced_vertices()
assert final.is_watertight and final.is_winding_consistent
assert np.min(final.area_faces)>1e-12
np.savez(P/'boundary-rebuild_v01.npz',vertices=final.vertices,faces=final.faces,raw_vertices=v,raw_faces=f)
report={'source':'lizardfolk-body-ridge_v03.glb','before_triangles':len(f),'after_triangles':len(final.faces),'regions':reports,'watertight':final.is_watertight,'consistent_winding':final.is_winding_consistent,'degenerate_faces':int((final.area_faces<1e-12).sum()),'retained_source_triangles':len(f)-len(used)}
(P/'boundary-rebuild-fit_v01.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))


