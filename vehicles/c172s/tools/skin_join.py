"""Sew intersecting exterior sheets and pierce them at the fittings.

Each sheet carries triangle positions, corner normals and material indices.
Both sides of a joint use the same intersection coordinates. Socket tools
only remove faces and never contribute their own walls to the aircraft.
"""

import numpy as np

from check_fairness import check_crown_blank
from skin_mesh import cross, recover, delaunay
from surfaces import unit
from skin_ports import ports, returns
from wing_data import plan
from wing_survey import fittings


def pairs(p,q):
    """Yield candidate triangle pairs with intersecting bounding boxes."""
    a,b = p.min(1),p.max(1)
    c,d = q.min(1),q.max(1)
    left = np.flatnonzero(((a <= d.max(0)) & (b >= c.min(0))).all(1))
    right = np.flatnonzero(((c <= b.max(0)) & (d >= a.min(0))).all(1))
    for chunk in range(0,len(left),96):
        u = left[chunk:chunk+96]
        i,j = np.nonzero(((a[u,None]<=d[right]) & (b[u,None]>=c[right])).all(2))
        if len(i):
            yield u[i],right[j]


def dot(a,b):
    """Compute dot products over the final axis."""
    return np.sum(a*b,axis=-1)


def cuts(p,q):
    """Find the two intersections on the triangle boundaries in each crossing."""
    results = {}
    for i,j in pairs(p,q):
        for a,b in ((p[i],q[j]),(q[j],p[i])):
            h,k = b[:,1]-b[:,0],b[:,2]-b[:,0]
            n = np.cross(h,k)
            d = dot(a-b[:,:1],n[:,None,:])
            mask = d>0
            m,s = np.where(mask!=np.roll(mask,1,axis=1))
            t = d[m,s]/(d[m,s]-d[m,s-1])
            x = a[m,s]+t[:,None]*(a[m,s-1]-a[m,s])
            r = x-b[m,0]
            u = dot(np.cross(r,k[m]),n[m])
            v = dot(np.cross(h[m],r),n[m])
            inside = (u>=0)&(v>=0)&(u+v<=dot(n[m],n[m]))
            for l,w in zip(m[inside],x[inside]):
                results.setdefault((i[l],j[l]),[]).append(w)
    return results


def insert(uv):
    """Split both neighbours of boundary points before recovering constraints."""
    faces = [(0,1,2)]
    for i,p in enumerate(uv[3:],3):
        result = []
        a,b,c = (uv[faces]-p).transpose(1,0,2)
        det = np.array([cross(a,b),cross(b,c),cross(c,a)]).T
        for tri,d in zip(faces,det):
            if min(d)<-1e-13:
                result.append(tri)
            else:
                for j,v in enumerate(d):
                    if v>1e-13:
                        result.append((tri[j],tri[(j+1)%3],i))
        faces = result
    return np.array(faces)


def subdivide(xyz,strokes,ns):
    """Insert intersection segments explicitly into the chart of this face."""
    a,b,c = xyz
    basis = np.stack((b-a,c-a),axis=0)
    points = np.array(list(dict.fromkeys(tuple(np.round(p,10)) for p in np.vstack(strokes))))
    uv = (points-a)@np.linalg.pinv(basis)
    weights = np.c_[1-uv.sum(1),uv]
    weights[abs(weights)<1e-7] = 0.
    weights /= weights.sum(1)[:,None]
    chart = np.vstack((np.eye(3),weights))[:,1:]
    idx = {tuple(p):i+3 for i,p in enumerate(points)}
    edges = [(idx[tuple(u)],idx[tuple(v)]) for u,v in np.round(strokes,10)]
    face = delaunay(chart)
    area = sum(cross(chart[face[:,1]]-chart[face[:,0]],chart[face[:,2]]-chart[face[:,0]]))
    if abs(area-1)>1e-12:
        face = insert(chart)
    recover(chart,face,edges)
    verts = np.vstack((xyz,points))
    return verts[face], np.vstack((ns,unit(weights@ns)))[face]


def regions(a, borders, keep_inside):
    """Propagate the local halfspace test only within regions bounded by cuts."""
    lookup = {}
    vertex = np.array([lookup.setdefault(tuple(p),len(lookup)) for p in a.reshape(-1,3)]).reshape(-1,3)
    seams = {tuple(sorted((lookup[tuple(p)],lookup[tuple(q)]))):normal
             for (p,q),normal in borders}
    edges = {}
    seed = {}
    parent = list(range(len(a)))
    def root(i):
        while parent[i] != i:
            parent[i] = parent[parent[i]]
            i = parent[i]
        return i
    for i, face in enumerate(vertex):
        for j in range(3):
            edge = tuple(sorted((face[j],face[j-1])))
            if edge in seams:
                v = a[i,j-2]-a[i,j]
                d = v @ seams[edge]
                seed[i] = d < 0
            elif edge in edges:
                parent[root(i)] = root(edges[edge])
            else:
                edges[edge] = i
    rule = {}
    for i,v in seed.items():
        if rule.setdefault(root(i),v) != v:
            raise ValueError(("inconsistent cut",i, a[i]))
    return np.array([rule.get(root(i),False)==keep_inside for i in range(len(a))])


def section(sheet,other,lines,side,keep_inside):
    """Split only the touched faces, retaining the chart and material tags."""
    p,n,g = sheet
    chords = {}
    borders = []
    for pair,seg in lines.items():
        x,y,z = other[pair[1-side]]
        borders.append((np.round(seg,10),np.cross(y-x,z-x)))
        if len(seg)!=2:
            raise ValueError(('ambiguous cut',pair,seg))
        chords.setdefault(pair[side],[]).append(seg)
    untouched = np.ones(len(p),bool)
    parts,normals,tags = [],[],[]
    for i,paths in chords.items():
        untouched[i] = False
        t,v = subdivide(p[i],paths,n[i])
        parts.append(t)
        normals.append(v)
        tags.extend([g[i]]*len(t))
    a = np.vstack([p[untouched],*parts])
    b = np.vstack([n[untouched],*normals])
    c = np.r_[g[untouched],np.array(tags,dtype=int)]
    mask = regions(a,borders,keep_inside)
    return a[mask],b[mask],c[mask]


def join(first,second):
    """Keep only exposed regions of the two intersecting shells."""
    lines = cuts(first[0],second[0])
    if not lines:
        raise ValueError("missing sheet intersection")
    left = section(first,second[0],lines,0,False)
    right = section(second,first[0],lines,1,False)
    return tuple(np.concatenate(t) for t in zip(left,right))


def quality(t):
    """Aspect measured against the longest edge, as in check_skin."""
    d = t - np.roll(t, 1, axis=1)
    return dot(d,d).max(1)/np.linalg.norm(np.cross(d[:,0],d[:,1]),axis=1)


def refine(sheet):
    """Bisect long edges across both incident sheets, including at the seam."""
    p,n,g = sheet
    for _ in range(500):
        a = quality(p.astype('f'))
        i = a.argmax()
        if a[i] < 222:
            return p,n,g
        lengths = np.linalg.norm(p[i]-np.roll(p[i],1,axis=0),axis=1)
        j = lengths.argmax()
        u,v = p[i,j],p[i,j-1]
        other = np.where((p==v).all(2)&(np.roll(p,1,axis=1)==u).all(2))

        # First remove sub-millimetre remnants of clipped edges.
        m = lengths.argmin()
        if lengths[m]<.002:
            x,y = p[i,m],p[i,m-1]
            left,right = (p==x).all(2),(p==y).all(2)
            both = left.any(1)&right.any(1)
            adjacent = np.flatnonzero((left.any(1)|right.any(1))&~both)
            def areas(t):
                return np.cross(t[:,1]-t[:,0],t[:,2]-t[:,0])
            for new in (y,x,(x+y)/2):
                trial = p[adjacent].copy()
                trial[(left|right)[adjacent]] = new
                if (dot(areas(trial),areas(p[adjacent]))>0).all() and quality(trial).max()<a[i]:
                    p[left|right] = new
                    p,n,g = p[~both],n[~both],g[~both]
                    break
            else:
                new = None
            if new is not None:
                continue
        if len(other[0]) != 1:
            raise ValueError(("sliver has no unique opposite edge", u, v))
        h,k = int(other[0].item()),int(other[1].item())
        # Flip a flat diagonal within the same sheet.
        x,y = p[i,j-2],p[h,k-2]
        swap = np.array([[x,v,y],[y,u,x]])
        def normal(t):
            return unit(np.cross(t[:,1]-t[:,0],t[:,2]-t[:,0]))
        if (g[i]==g[h] and quality(swap).max()<a[i] and
                (dot(normal(swap),normal(p[[i,h]]))>.999).all()):
            nx,ny = n[i,j-2],n[h,k-2]
            p[[i,h]] = swap
            n[[i,h]] = [[nx,n[i,j-1],ny],[ny,n[h,k-1],nx]]
            continue
        # Split at the orthogonal foot on the long edge.
        t = np.clip((p[i,j-2]-u)@(v-u)/((v-u)@(v-u)),.12,.88)
        mid = u*(1-t)+v*t
        for row,col,r in ((i,j,t),(h,k,1-t)):
            m = unit(n[row,col]*(1-r)+n[row,col-1]*r)
            for data,x in ((p,mid),(n,m)):
                tri = data[row].copy()
                tri[col] = x
                data[row,col-1] = x
                if data is p:
                    p = np.concatenate((p,tri[None]))
                else:
                    n = np.concatenate((n,tri[None]))
        g = np.r_[g,g[i],g[h]]
    raise ValueError(('unresolved sliver',a[i],p[i]))


def window_specs():
    """Socket centres and cutter dimensions in mm at the neutral pose."""
    return {
        'cab': [((543,422,-455),(142,60,70)), ((503,-467,-514),(128,130,25)),
                *fittings("cabin")],
        'wing': list(fittings("wing")),
        'fixed': [((x,-4727,364),(24,48,22)) for x in (554,844,1527)],
        'Elevator': [((x,-4779,364),(24,44,22)) for x in (554,844,1527)],
        'fin': [((0,y,z),(22,32,6)) for y,z in ((-4749,510),(-5042,1140),(-5311,1660))],
        'Rudder': [((0,y,z),(28,49,24)) for y,z in ((-4797,472),(-5109,1136),(-5360,1661))]
    }


def boxes(group):
    """Panel clips in aircraft space. Keep tools off exact mesh station planes."""
    corners = np.array([[x,y,z] for x in (-1,1) for y in (-1,1) for z in (-1,1)])
    faces = []
    for a,b,c,d in [(0,1,3,2),(4,6,7,5),(0,4,5,1),(2,3,7,6),(0,2,6,4),(1,5,7,3)]:
        faces.extend(((a,b,c),(a,c,d)))
    for mid,size in ports(group):
        centre = np.array(mid)+[.071,.047,.039]
        if group in ('Rudder','Elevator') and mid[2] in (366,361):
            # Transverse spindle. Elliptical relief includes the sweep in yaw.
            from surfaces import Mesh
            tool = Mesh()
            tool.revolve(np.zeros(3),[1,0,0],[(-1,1),(1,1)],16)
            rings = np.vstack(tool.points)[np.vstack(tool.faces)]
            yield (centre+rings*size*.5)/1000
        else:
            yield (centre+corners[faces]*size*.5)/1000
    for centre,size in window_specs()[group]:
        for side in ((-1,1) if centre[0] else (1,)):
            mid = (np.array(centre)+[.071,.047,.039])*[side,1,1]
            yield (mid+corners[faces]*size*.5)/1000


def punch(sheet,group):
    """Pierce the sheet while retaining the original triangle normals at the rim."""
    tool = np.vstack(list(boxes(group)))
    lines = cuts(sheet[0],tool)
    return section(sheet,tool,lines,0,False)


def trim_root(sheet):
    """Delete both coincident partitions at the cap joint."""
    p,n,g = sheet
    trim = (abs(abs(p[:,:,0])-plan.panel_start)<1e-6).all(1)
    if trim.sum()!=124:
        raise ValueError('wing root section changed')
    return p[~trim],n[~trim],g[~trim]


def sew(assembly):
    """Join buried fixed skins, then pierce the current poses of the fittings."""
    from skin_foils import form_tips

    from wing_motion import schedule
    schedule(assembly)
    form_tips(assembly)
    meshes = assembly.meshes
    def load(names,offset=0,delta=0):
        parts = []
        for i,k in enumerate(names,offset):
            m = meshes[k]
            f = np.vstack(m.faces)
            p = np.vstack(m.points).astype('f').astype(float)
            parts.append((p[f]+delta,np.vstack(m.normals)[f],np.full(len(f),i)))
        return tuple(np.concatenate(rows) for rows in zip(*parts))

    def save(names,sheet,group,delta=0):
        p,n,g = refine(sheet)
        returns(assembly,group,p,delta)
        for i,k in enumerate(names):
            m = meshes[k]
            pos = (p[g==i]-delta).reshape(-1,3)
            data = np.c_[pos,n[g==i].reshape(-1,3)]
            _,keep,index = np.unique(data,axis=0,return_index=True,return_inverse=True)
            m.points = [pos[keep]]
            m.normals = [data[keep,3:]]
            m.faces = [index.reshape(-1,3)]
            m.count = len(keep)

    def air(names):
        return ['Airframe/'+n for n in names.split()]

    names = air('TailCone TailServices/Enamel TailServices/Seam')
    body = load(names)
    check_crown_blank(body[0])
    for part in ('Fin','Stabilizer'):
        # Resolve the exact coincidence of centre-plane edges before clipping.
        leaf = air(part)
        body = join(body,load(leaf,len(names),[.0000372,.0000193,.0000131]))
        names.extend(leaf)
    save(names,punch(punch(body,'fin'),'fixed'),'fixed')
    from skin_fittings import tail_root_covers
    tail_root_covers(assembly)
    names = air('HighWingTrim WingServices/RootNose WingServices/CoveReturn')
    save(names,punch(trim_root(load(names)),'wing'),'wing')
    names = air('CabinTrim CabinWhite GearStruts')
    save(names,punch(load(names),'cab'),'cab')
    for part in ('Elevator','Rudder'):
        path = 'ControlSurfaces/'+part
        root = assembly.stage.GetPrimAtPath('/C172/'+path)
        origin = np.array(root.GetAttribute('xformOp:translate').Get())
        names = [path+'/Surface']
        save(names,punch(load(names,delta=origin),part),part,origin)
    from skin_baggage import fair_starboard
    fair_starboard(assembly)
