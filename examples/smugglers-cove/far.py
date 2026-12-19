"""Distance meshes for Smuggler's Cove, after landscape_cook.painted_mesh.

simplify(name, vertices, indices, level) returns the same 12-float vertex
layout and uint32 triangles. Level 0 is distant, 1 intermediate, 2 original.
Requires NumPy and SciPy, both used by landscape_cook.
"""
import numpy as np
from scipy.sparse import coo_matrix
from scipy.sparse.csgraph import connected_components


def _dot(a, b):
    return np.einsum('ij,ij->i', a, b)


def _norm(a):
    return np.sqrt(_dot(a, a))


def _normal(p):
    return np.cross(p[:, 1] - p[:, 0], p[:, 2] - p[:, 0])


def _signed_uv(t):
    x = t[:, 1] - t[:, 0]
    y = t[:, 2] - t[:, 0]
    return x[:, 0]*y[:, 1] - x[:, 1]*y[:, 0]


def _compact(v, f):
    active, ix = np.unique(f.reshape(-1), return_inverse=True)
    return v[active], ix.reshape(-1, 3).astype('<u4')


def _components(count, faces):
    ends = (faces.ravel(), np.roll(faces, -1, 1).ravel())
    graph = coo_matrix((np.ones(faces.size, dtype=np.uint8), ends), shape=(count, count))
    return connected_components(graph, directed=False)


def _canopy(v, f, level):
    """Thin complete islands in 3D with area compensation, retaining extremities."""
    if len(f) < 450:
        return v, f
    count, group = _components(len(v), f)
    if count < 64 or count < len(f)*.26:
        return v, f
    slot = group[f[:, 0]]
    p = v[:, :3].astype(float)
    pts = p[f]
    area = _norm(_normal(pts))
    mass = np.bincount(slot, area, minlength=count)
    center = np.stack([np.bincount(slot, area*c, minlength=count)
                       for c in pts.mean(1).T], axis=1) / np.maximum(mass[:, None], 1.e-16)
    tris = np.bincount(slot, minlength=count)
    lo, hi = p.min(0), p.max(0)
    # Large connected pieces are structural. Keep them intact, along with
    # every support point of the original crown, including diagonal views.
    locked = (tris > 6) | (mass > mass.sum()*.005)
    dirs = np.indices((3, 3, 3)).reshape(3, -1) - 1
    locked[group[(p @ dirs).argmax(0)]] = True
    span = hi-lo
    density = .5*mass.sum()/max(1.e-10,np.mean(span*np.roll(span,1)))
    # Sparse crowns need a few more individual leaves to hold their outline.
    sparse = density < 1.5
    target = max(80, int(len(f)*(.19 if sparse else .155, .45)[level]))
    xyz = (center - lo) / np.maximum(hi-lo, 1.e-8)
    # A stable jitter breaks ties between near-identical leaf cards. Selection
    # uses both physical area and triangle count for double-triangle leaves.
    jitter = np.random.default_rng(815).uniform(.82, 1.18, count)
    priority = mass * jitter / np.sqrt(tris)
    priority[locked] = np.inf
    low, high, best = 1, 96, None
    while low <= high:
        n = (low+high)//2
        x, y, z = np.clip((xyz*n).astype(int), 0, n-1).T
        cells = x + n*(y+n*z)
        order = np.lexsort((-priority, cells))
        sample = order[np.r_[True, np.diff(cells[order]) != 0]]
        use = locked.copy()
        use[sample] = True
        cost = tris[use].sum()
        if best is None or abs(cost-target) < best[0]:
            best = (abs(cost-target), use, cells)
        if cost < target:
            low = n+1
        else:
            high = n-1
    use,cells = best[1:]
    active, ix = np.unique(f[use[slot]].ravel(), return_inverse=True)
    result = v[active].copy()
    ids = group[active]
    delta = p[active]-center[ids]
    # An entire UV island receives the same positive scale. No island
    # crosses its source AABB and all normals, wind, tangent and UVs survive.
    limit = np.full(count, (2.55 if sparse else 2.90, 1.68)[level])
    limit[locked] = 1.
    room = np.where(delta > 0., hi-center[ids], center[ids]-lo)
    np.minimum.at(limit, ids, np.min(room/np.maximum(np.abs(delta), 1.e-16), axis=1))
    limit = np.maximum(1., limit)
    # Keep sparse edges closer to their natural leaf size and put the
    # compensating area in the canopy interior, where the lost cards were.
    represented = np.bincount(cells, mass)[cells]
    kept = np.bincount(cells, mass*use)[cells]
    local = represented/np.maximum(kept, 1.e-12)
    total = mass.sum()/max(1.e-12, mass[use].sum())
    weight = np.clip(.25+.30*density,.55,1.)
    scale = np.minimum(limit, np.sqrt(np.maximum(1.,weight*local+(1.-weight)*total)))
    result[:, :3] = center[ids] + delta*scale[ids, None]
    return result, ix.reshape(-1, 3).astype('<u4')


def _twigs(v, f, level):
    """Keep complete geometric sprigs, including every split bark seam."""
    p = v[:, :3].copy()
    p[p == 0] = 0
    _, nodes, which = np.unique(p.view('V12').ravel(),return_index=True,return_inverse=True)
    count, group = _components(len(nodes),which[f])
    if count < 60:
        return v, f
    group = group[which]
    ids = group[f[:,0]]
    pts = p[f]
    weights = _norm(_normal(pts))
    mass = np.bincount(ids,weights)
    center = np.stack([np.bincount(ids,weights*c) for c in pts.mean(1).T],axis=1)
    center /= np.maximum(mass[:,None],1.e-12)
    protected = (mass > mass.sum()*.016)
    protected[group[p.argmin(0)]] = True
    protected[group[p.argmax(0)]] = True
    pick = int(count*(.42,.77)[level])
    n = round(pick**(1/3))
    x,y,z = np.minimum(n-1,np.maximum(0,(center-p.min(0))/np.maximum(np.ptp(p,axis=0),1.e-6)*n)).astype(int).T
    cells = x+n*(y+n*z)
    order = np.lexsort((-mass,cells))
    chosen = protected.copy()
    chosen[order[np.r_[True, np.diff(cells[order])!=0]]] = True
    extra = np.argsort(-mass,kind='stable')
    chosen[extra[~chosen[extra]][:max(0,pick-chosen.sum())]]=True
    return _compact(v,f[chosen[ids]])


def _quadrics(p, faces):
    pts = p[faces]
    normals = _normal(pts)
    length = _norm(normals)
    plane = np.column_stack((normals, -_dot(normals, pts[:, 0])))
    plane /= np.maximum(length[:, None], 1.e-12)
    planes = (plane[:, :, None]*plane[:, None, :])*np.sqrt(length[:, None, None])
    q = np.zeros((len(p), 4, 4))
    for corner in faces.T:
        np.add.at(q, corner, planes)
    # Open leaves and cloth-like strips have little plane error within their
    # surface. Perpendicular planes retain the outline and sharp corners.
    a = faces.ravel()
    b = np.roll(faces, -1, 1).ravel()
    _, first, counts = np.unique(np.minimum(a,b)*len(p)+np.maximum(a,b),
                                  return_index=True, return_counts=True)
    boundary = first[counts==1]
    u, v = a[boundary], b[boundary]
    side = np.cross(p[v]-p[u], normals[boundary//3])
    side /= np.maximum(1.e-14, _norm(side)[:,None])
    constraint = np.column_stack((side, -_dot(side,p[u])))
    planes = constraint[:,:,None]*constraint[:,None,:]*_norm(p[v]-p[u])[:,None,None]*2.
    np.add.at(q, u, planes)
    np.add.at(q, v, planes)
    return q


def _collapse(v, f, fraction):
    """Batched endpoint quadric collapses, synchronized across UV seams."""
    if len(f) < 36:
        return v, f
    original = v[:, :3].copy()
    # Geometry is welded independently from attributes. A seam has one
    # position but as many independent UV/normal/tangent wedges as authored.
    original[original == 0] = 0
    packed = original.view('V12').ravel()
    _, unique, which = np.unique(packed, return_index=True, return_inverse=True)
    p = v[unique, :3].astype(float)
    p -= p.mean(0)
    p /= max(np.ptp(p, axis=0).max(), 1.e-7)
    faces = which[f]
    n = len(p)
    eye = np.arange(n)
    q = _quadrics(p, faces)
    locked = np.zeros(n, bool)
    locked[p.argmin(0)] = True
    locked[p.argmax(0)] = True
    refs = _normal(p[faces])
    uv_area = _signed_uv(v[f, 6:8])
    target = max(28, int(len(f)*fraction))
    attempts = 0
    banned = np.zeros(n, bool)
    for _ in range(30):
        if len(f) <= target*1.04:
            break
        a = faces.ravel()
        b = np.roll(faces, -1, 1).ravel()
        # A boundary vertex may slide along the boundary, never inward.
        keys = np.minimum(a,b)*n+np.maximum(a,b)
        edges, counts = np.unique(keys, return_counts=True)
        s, d = edges//n, edges%n
        boundary = np.zeros(n, bool)
        boundary[s[counts==1]] = True
        boundary[d[counts==1]] = True
        s, d = np.r_[s, d], np.r_[d, s]
        counts = np.tile(counts, 2)
        valid = (~locked[s] & ~banned[s] & (s != d) & (counts <= 2)
                 & (~boundary[s] | (counts==1)))
        s, d, counts = s[valid], d[valid], counts[valid]
        if len(s)==0:
            break
        x = np.column_stack((p[d],np.ones(len(s))))
        error = np.einsum('ni,nij,nj->n',x,q[s],x)
        delta = p[s]-p[d]
        cost = np.maximum(error,0.) + .0007*_dot(delta,delta)
        # Local minima over adjacent vertices give an independent set.
        # No two moved vertices share a triangle in the same batch.
        cost *= 1. + 1.e-8*((s*3511+d*2753) % 797)
        lowest = np.full(n,np.inf)
        np.minimum.at(lowest,s,cost)
        local = lowest.copy()
        np.minimum.at(local,a,lowest[b])
        np.minimum.at(local,b,lowest[a])
        chosen = np.flatnonzero((local[s]==cost) & np.isfinite(cost))
        if not len(chosen):
            break
        chosen = chosen[np.argsort(cost[chosen],kind='stable')]
        limit = np.searchsorted(np.cumsum(counts[chosen]), len(f)-target)+1
        chosen = chosen[:limit]
        source, dest = s[chosen], d[chosen]
        move = eye.copy()
        move[source] = dest
        proposed = move[faces]
        gone = ((proposed[:,0] == proposed[:,1]) | (proposed[:,1] == proposed[:,2])
                | (proposed[:,2] == proposed[:,0]))
        # Transfer attributes along real edges only. Separate incident charts
        # retain their original wedges when no matched endpoint exists.
        remap = np.arange(len(v))
        active = move != eye
        src, dst = f[gone], proposed[gone]
        if len(src):
            edge = which[src]
            si, sj = np.nonzero(active[edge])
            di = (sj+1)%3
            di = np.where(edge[si,di]==dst[si,sj],di,(sj+2)%3)
            left, right = src[si,sj], src[si,di]
            condition = ((v[left,10]*v[right,10]>0) &
                         (_dot(v[left,3:6],v[right,3:6])>.15))
            left, right = left[condition],right[condition]
            remap[left] = right
            conflicts = left[remap[left] != right]
            remap[conflicts] = conflicts
        proposed_f = remap[f]
        changed = active[faces].any(1) & ~gone
        reverted = np.zeros(n,bool)
        if changed.any():
            normal = _normal(p[proposed[changed]])
            ref = refs[changed]
            old = _normal(p[faces[changed]])
            area = _norm(normal)
            keep = ((_dot(normal,ref) > .12*area*_norm(ref)) &
                    (_dot(normal,old) > .2*area*_norm(old)) &
                    (area > .06*_norm(old)))
            old_uv, new_uv = uv_area[changed], _signed_uv(v[proposed_f[changed],6:8])
            keep &= (np.abs(old_uv)<1.e-12) | (old_uv*new_uv>0)
            rejected = faces[changed][~keep]
            reverted[rejected] = True
        # Avoid creating duplicate facets, non-manifold edges, or removing
        # the last face at a support vertex. Reject a whole conflicting batch
        # locally so paired wedges never separate on opposite sides of a seam.
        trial = move.copy()
        trial[reverted] = eye[reverted]
        survivors = ~(gone & (active[faces] & ~reverted[faces]).any(1))
        reduced = trial[faces[survivors]]
        if len(reduced):
            staged = np.sort(reduced, axis=1)
            key = (staged[:,0]*n+staged[:,1])*n+staged[:,2]
            order = np.argsort(key,kind='stable')
            repeated = key[order[1:]] == key[order[:-1]]
            if repeated.any():
                conflict = order[np.r_[False,repeated] | np.r_[repeated,False]]
                reverted[faces[survivors][conflict]] = True
            left = reduced.ravel()
            right = np.roll(reduced,-1,1).ravel()
            tags = np.minimum(left,right)*n + np.maximum(left,right)
            tag, freq = np.unique(tags,return_counts=True)
            if np.any(freq>2):
                bad = np.isin(tags,tag[freq>2]).reshape(-1,3).any(1)
                reverted[faces[survivors][bad]]=True
            touched = np.bincount(left,minlength=n)
            if np.any(locked & (touched==0)):
                reverted[faces[(locked[faces] & (touched[faces]==0)).any(1)]] = True
        failed = reverted & active
        banned[:] = failed
        good = active & ~failed
        if not good.any():
            attempts += 1
            if attempts >= 2:
                break
            continue
        attempts = 0
        move[failed] = eye[failed]
        remap[failed[which]] = np.flatnonzero(failed[which])
        np.add.at(q,move[good],q[good])
        which = move[which]
        f = remap[f]
        faces = which[f]
        keep = ((faces[:,0] != faces[:,1]) & (faces[:,1] != faces[:,2]) &
                (faces[:,2] != faces[:,0]))
        f, faces, refs, uv_area = f[keep], faces[keep], refs[keep], uv_area[keep]
    out = v.copy()
    out[:, :3] = v[unique[which], :3]
    return _compact(out,f)


def simplify(name, verts, indices, level):
    """Return a distance tier for one cooked Cove mesh, in original material order."""
    label = str(name).split('/')[-1].lower().removesuffix('.glb')
    if level >= 2 or not label.startswith(('sm_island_', 'sm_calathea_', 'sm_pachira_',
            'sm_coast_', 'sm_coastal_', 'sm_sand_rocks_', 'sm_cannon_',
            'sm_wooden_barrels_', 'sm_wooden_crate_')):
        return verts, indices
    v = np.asarray(verts,dtype='<f4')
    f = np.asarray(indices,dtype='<u4').reshape(-1,3)
    level = int(level > 0)
    if not len(f):
        return verts, indices
    # In the cooked layout, 11 holds 32 + the material array layer. All
    # offsets below follow Smuggler's Cove materials/index.json.
    slots = v[f[:,0],11].astype(int)-32
    vertices, triangles = [], []
    offset = 0
    for slot in dict.fromkeys(slots):
        chunk, faces = _compact(v, f[slots==slot])
        if slot == 31:  # detached leaves on island trees and shrubs
            chunk, faces = _canopy(chunk, faces, level)
        else:
            ratio = (.17,.47)[level]
            if slot == 30:  # separate woody sprigs
                chunk, faces = _twigs(chunk, faces, level)
            if slot == 24:  # calathea
                ratio = (.15,.36)[level]
            elif slot in (25,26):  # pachira foliage and stems
                ratio = (.215,.39)[level]
            elif slot in (20,21):  # curved barrel staves
                ratio = (.43,.65)[level]
            elif slot in (19,22,23):  # cannon and crates
                ratio = (.32,.55)[level]
            chunk, faces = _collapse(chunk, faces, ratio)
        vertices.append(chunk)
        triangles.append(faces+offset)
        offset += len(chunk)
    return np.concatenate(vertices), np.concatenate(triangles)
