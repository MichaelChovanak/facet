import json, hashlib
from pathlib import Path
import numpy as np
import trimesh
from scipy.spatial import cKDTree
OUT=Path(__file__).resolve().parent
report={}
for version in ['v04','v07']:
    path=OUT/f'lizardfolk-female_geometry_21_{version}.glb'
    m=trimesh.load(path,force='mesh',process=False)
    counts=np.bincount(m.edges_unique_inverse)
    angles=np.degrees(m.face_adjacency_angles)
    # Diagnostic only: geometric neighborhoods, no mesh modifications.
    height=np.ptp(m.vertices[:,1]);radius=.025*height
    centers=m.triangles_center;tree=cKDTree(centers)
    rng=np.random.default_rng(42)
    samples=rng.choice(len(centers),min(1000,len(centers)),replace=False,p=m.area_faces/m.area)
    residual=[];normal_spread=[]
    for face in samples:
        ids=tree.query_ball_point(centers[face],radius)
        if len(ids)<6: continue
        points=centers[ids];weights=m.area_faces[ids];weights=weights/weights.sum()
        mean=(points*weights[:,None]).sum(axis=0)
        delta=points-mean
        _,vectors=np.linalg.eigh((delta*weights[:,None]).T@delta)
        n=vectors[:,0]
        residual.append(float(np.sqrt((weights*(delta@n)**2).sum())/height))
        deviation=np.degrees(np.arccos(np.clip(np.abs(m.face_normals[ids]@n),0,1)))
        normal_spread.append(float(np.quantile(deviation,.9)))
    residual=np.array(residual);normal_spread=np.array(normal_spread)
    report[version]=dict(sha256=hashlib.sha256(path.read_bytes()).hexdigest(),vertices=len(m.vertices),triangles=len(m.faces),watertight=bool(m.is_watertight),boundary_edges=int((counts==1).sum()),edges_over_two_faces=int((counts>2).sum()),bounds=m.bounds.tolist(),edge_angle_percentiles=dict(zip(['p25','p50','p75','p90','p95'],np.percentile(angles,[25,50,75,90,95]).tolist())),adjacent_edges_below_degrees={str(t):float((angles<t).mean()*100) for t in [2,5,10,20]},neighborhood_radius_fraction_height=.025,sampled_neighborhoods=len(residual),median_local_plane_rms_fraction_height=float(np.median(residual)),median_neighborhood_p90_normal_deviation_degrees=float(np.median(normal_spread)),neighborhoods_with_rms_below_0005_height_and_normals_within_5deg_pct=float(((residual<.0005)&(normal_spread<5)).mean()*100))
report['limitations']='Different references, same generation settings. Local neighborhoods use face centroids and can cross disconnected nearby surfaces. Diagnostics are approximate, not correspondence-based ridge preservation or a cleanup operation. Small adjacent normal angles do not establish a broad planar facet. No geometry is modified.'
(OUT/'base-planarity_v07.json').write_text(json.dumps(report,indent=2))
print(json.dumps(report,indent=2))
