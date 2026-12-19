"""Far foliage LODs from the actual detached leaf cards in the artist mesh.

Preserve bark and other connected structure. Thin out detached foliage
across a 3D grid, keeping a representative UV island in each occupied cell
and expanding retained leaf area to limit changes in silhouette density.
"""
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components


def thin_leaves(v, faces, target):
    faces=faces.reshape(-1,3)
    if len(faces)<=target*1.25:
        return v,faces
    edges=(faces.ravel(),np.roll(faces,1,axis=1).ravel())
    graph=coo_matrix((np.ones(faces.size,dtype=np.uint8),edges),shape=(len(v),len(v)))
    count,labels=connected_components(graph,directed=False)
    if count<12:
        return v,faces
    groups=labels[faces[:,0]]
    tris=np.bincount(groups,minlength=count)
    pts=v[faces,:3]
    area=np.linalg.norm(np.cross(pts[:,1]-pts[:,0],pts[:,2]-pts[:,0]),axis=1)
    mass=np.bincount(groups,area,minlength=count)
    points=pts.mean(axis=1)
    centroid=np.column_stack([np.bincount(groups,x*area,minlength=count) for x in points.T])
    centroid/=np.maximum(1.e-12,mass[:,None])
    material=v[faces[:,0],11].astype(int)
    hist=np.zeros(count,dtype=int)
    np.maximum.at(hist,groups,material)
    span=np.ptp(v[:,:3],axis=0)
    # Long strips and branches provide the silhouette. Use deterministic
    # area-weighted priorities for the remaining detached islands.
    keep_structure=(tris>np.clip(np.percentile(tris,93)*3.,24,100)) | (mass>mass.sum()*.035)
    rand=np.random.default_rng(907+len(faces))
    priorities=mass**.54*rand.uniform(.72,1.32,count)/np.maximum(1,tris)**.13
    normalized=(centroid-v[:,:3].min(axis=0))/np.maximum(span,.00001)
    def thin(n):
        cells=np.clip((normalized*n).astype(int),0,n-1)
        keys=cells[:,0]+n*(cells[:,1]+n*(cells[:,2]+n*hist))
        ordered=np.lexsort((-priorities,keys))
        best=ordered[np.r_[True,np.diff(keys[ordered])!=0]]
        use=keep_structure.copy()
        use[best]=True
        return use
    lo,hi=1,61
    options=[]
    while lo<=hi:
        mid=(lo+hi)//2
        use=thin(mid)
        budget=tris[use].sum()
        options.append((abs(budget-target),use))
        if budget>target:
            hi=mid-1
        else:
            lo=mid+1
    chosen=min(options,key=lambda pair:pair[0])[1]
    if tris[chosen].sum()>.92*len(faces):
        return v,faces
    active,indices=np.unique(faces[chosen[groups]].ravel(),return_inverse=True)
    out=v[active].copy()
    ids=labels[active]
    boost=np.sqrt(mass[~keep_structure].sum()/max(1.e-8,mass[chosen&~keep_structure].sum()))
    scale=np.where(keep_structure[ids],1.,np.clip(boost,.98,1.81))
    out[:,:3]=centroid[ids]+(out[:,:3]-centroid[ids])*scale[:,None]
    return out,indices.reshape(-1,3).astype("<u4")
