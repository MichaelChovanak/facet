"""Connected planar patches, robust plane fits and bounded shared-ridge projection."""
from pathlib import Path
import json,time
import numpy as np,trimesh
from collections import deque
OUT=Path(__file__).resolve().parent
start=time.time()
m=trimesh.load(OUT/'lizardfolk-female_geometry_21_v07.glb',force='mesh',process=False)
v=m.vertices[:,[0,2,1]].copy();v[:,1]*=-1
m=trimesh.Trimesh(v,m.faces,process=False);f=m.faces;c=m.triangles_center;n=m.face_normals;a=m.area_faces
adj=m.face_adjacency;neighbors=[[] for _ in f]
for i,j in adj:neighbors[i].append(j);neighbors[j].append(i)
# Filter normals only for patch detection, never smooth the source vertices.
sn=n.copy()
for iteration in range(3):
    accum=sn*a[:,None];weights=a.copy()
    i,j=adj.T;w=np.exp((np.sum(sn[i]*sn[j],axis=1)-1)/.045)
    np.add.at(accum,i,sn[j]*(a[j]*w)[:,None]);np.add.at(weights,i,a[j]*w)
    np.add.at(accum,j,sn[i]*(a[i]*w)[:,None]);np.add.at(weights,j,a[i]*w)
    sn=accum/np.linalg.norm(accum,axis=1)[:,None]
labels=np.full(len(f),-1,dtype=int);groups=[]
for seed in np.argsort(-a):
    if labels[seed]>=0:continue
    label=len(groups);labels[seed]=label;group=[seed];todo=deque([seed])
    sensitive=c[seed,2]>.48 or c[seed,2]<-.77 or (abs(c[seed,0])>.30 and c[seed,2]<-.10)
    distance=.0025 if sensitive else .0045
    radius=.07 if sensitive else .16
    cosine=np.cos(np.radians(23 if sensitive else 28))
    while todo:
        cur=todo.popleft()
        for j in neighbors[cur]:
            if labels[j]>=0:continue
            delta=c[j]-c[seed]
            if sn[j]@sn[seed]<cosine or abs(delta@sn[seed])>distance or delta@delta>radius*radius:continue
            labels[j]=label;group.append(j);todo.append(j)
    groups.append(group)
print('Initial connected patches',len(groups),flush=True)
def fit(ids):
    points=c[ids];normals=n[ids];weights=a[ids].copy()
    mean_normal=(normals*weights[:,None]).sum(0);mean_normal/=np.linalg.norm(mean_normal)
    normal=mean_normal
    for _ in range(4):
        mean=(points*weights[:,None]).sum(0)/weights.sum();delta=points-mean
        cov=(delta*weights[:,None]).T@delta/weights.sum()
        _,vec=np.linalg.eigh(cov);candidate=vec[:,0]
        if candidate@mean_normal<0:candidate=-candidate
        # Thin/undersampled patches must not produce a spurious tilted plane.
        normal=candidate if len(ids)>=8 and candidate@mean_normal>.94 else mean_normal
        d=normal@mean;res=abs(points@normal-d)
        weights=a[ids]/np.sqrt(1+(res/.0015)**2)
    return normal,float(d),float(np.sqrt(np.average((points@normal-d)**2,weights=a[ids])))
planes=[fit(ids) for ids in groups]
# Absorb small splinter patches into adjacent compatible planes.
for _ in range(3):
    changed=0
    for k in np.argsort([sum(a[ids]) for ids in groups]):
        ids=groups[k]
        if not ids or len(ids)>10:continue
        candidates=set(labels[j] for i in ids for j in neighbors[i]);candidates.discard(k)
        best=None
        for target in candidates:
            if len(groups[target])<len(ids):continue
            normal,d,_=planes[target]
            err=np.max(abs(c[ids]@normal-d))
            angle=planes[k][0]@normal
            if err<.003 and angle>.88:
                cost=err+.005*(1-angle)
                if best is None or cost<best[0]:best=(cost,target)
        if best:
            target=best[1];groups[target]+=ids;labels[ids]=target;groups[k]=[];planes[target]=fit(groups[target]);changed+=1
    if not changed:break
# Combine compatible broad patches before solving shared intersections.
for pass_id in range(5):
    pairs=set(tuple(sorted((int(labels[i]),int(labels[j])))) for i,j in adj if labels[i]!=labels[j])
    ordered=sorted(pairs,key=lambda pair: -(planes[pair[0]][0]@planes[pair[1]][0]))
    merged=0
    for k,t in ordered:
        if not groups[k] or not groups[t]:continue
        if planes[k][0]@planes[t][0]<np.cos(np.radians(18)):continue
        ids=groups[k]+groups[t]
        if np.max(np.ptp(c[ids],axis=0))>.35:continue
        normal,d,rms=fit(ids)
        if rms>.0025 or np.quantile(abs(c[ids]@normal-d),.98)>.005:continue
        groups[k]=ids;groups[t]=[];labels[ids]=k;planes[k]=(normal,d,rms);merged+=1
    print('Merged patch pass',pass_id,merged,flush=True)
    if not merged:break

valid=[len(ids)>=8 and sum(a[ids])>.00018 and planes[k][2]<.003 for k,ids in enumerate(groups)]
vertex_faces=[[] for _ in v]
for i,face in enumerate(f):
    for j in face:vertex_faces[j].append(i)
result=v.copy();caps=np.full(len(v),.012)
caps[v[:,2]>.48]=.004;caps[v[:,2]<-.77]=.004
caps[(abs(v[:,0])>.30)&(v[:,2]<-.10)]=.003
mode_counts={'plane':0,'ridge':0,'corner':0,'unfitted':0,'bounded':0}
for i,p in enumerate(v):
    region_ids=set(labels[vertex_faces[i]])
    if any(not valid[k] for k in region_ids):mode_counts['unfitted']+=1;continue
    ns=np.array([planes[k][0] for k in region_ids]);ds=np.array([planes[k][1] for k in region_ids])
    # Singular-value cutoff protects nearly parallel intersections from spikes.
    u,s,vt=np.linalg.svd(ns,full_matrices=False);keep=s>max(.12,s[0]*.12)
    offset=vt[keep].T@((u[:,keep].T@(ds-ns@p))/s[keep])
    length=np.linalg.norm(offset)
    if length>caps[i]:offset*=caps[i]/length;mode_counts['bounded']+=1
    result[i]=p+offset
    mode_counts['plane' if len(region_ids)==1 else 'ridge' if len(region_ids)==2 else 'corner']+=1
# Prevent face collapse/orientation reversal by backing off only incident vertices.
factor=np.ones(len(v));raw_cross=np.cross(v[f[:,1]]-v[f[:,0]],v[f[:,2]]-v[f[:,0]])
raw_area=np.linalg.norm(raw_cross,axis=1);raw_normal=raw_cross/raw_area[:,None]
for iteration in range(25):
    trial=v+(result-v)*factor[:,None]
    cross=np.cross(trial[f[:,1]]-trial[f[:,0]],trial[f[:,2]]-trial[f[:,0]])
    area=np.linalg.norm(cross,axis=1)
    bad=(area<raw_area*.15)|(np.sum(cross*raw_normal,axis=1)<area*.20)
    if not bad.any():break
    factor[np.unique(f[bad])]*=.5
else:raise RuntimeError('Projection could not satisfy face safety checks')
result=trial
np.savez(OUT/'body-ridge-fit_v02.npz',vertices=result,faces=f,raw_vertices=v,labels=labels,plane_normals=np.array([p[0] for p in planes]),plane_offsets=np.array([p[1] for p in planes]),valid_planes=np.array(valid))
movement=np.linalg.norm(result-v,axis=1)
report=dict(initial_patches=len(groups),active_patches=sum(bool(ids) for ids in groups),valid_planes=sum(valid),fitted_face_fraction=float(sum(len(ids) for k,ids in enumerate(groups) if valid[k])/len(f)),projection_modes=mode_counts,moved_vertices=int((movement>1e-7).sum()),max_vertex_movement=float(movement.max()),rms_vertex_movement=float(np.sqrt(np.mean(movement**2))),safety_backoff_vertices=int((factor<1).sum()),safety_iterations=iteration,remaining_reversed_or_collapsed_faces=int(bad.sum()),seconds=time.time()-start)
(OUT/'body-ridge-fit_v02.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))
