"""Wing survey place records only. Coordinates are registered unless explicitly jigged."""
import numpy as np
from skin_mesh import Cast,Fasteners,stud
from wing_survey import spec,jig
from wing_data import INCH, BREAK, lights


def records(side,face,kind):
    """Return fitted rows, preserving one-sided evidence."""
    key = 'R' if side>0 else 'L'
    label = 'upper' if face>0 else 'lower'
    for r in spec.rows:
        if r.side in (key,'both') and r.face==label and r.kind in kind:
            yield r


def xy(r,side=1):
    # Bellcrank plate must land wholly on the return, inside its 45 mm allowance.
    if r.id=="520BB/620DB":
        from wing_survey import bank, lower_depth
        x = r.WS0_in*INCH
        edge = bank(x,lower_depth(x,False),-1)[1]
        return np.array([side*x,max(r.y0_m,edge+r.span_mm/2000+.008)])
    return np.array([r.WS0_in*INCH*side,r.y0_m])


def jig_xy(r,side=1):
    return jig([*xy(r,side),0])[:2]


def circles(side):
    """True apertures for photo-resolved lids, including both port inspections."""
    for r in records(side,-1,('cover',)):
        if r.id in ('510BB','510EB','510/610GB','510/610HB','510/610MB','520CB/620EB','520FB/620HB'):
            yield r,jig_xy(r,side),r.span_mm/2000


def routes(side,face):
    """Clear holes and fittings before enumerating full pitch along each row."""
    from wing_survey import bank, lower_depth, depth, surface, spec
    blocks = []
    for r in records(side,face,('cover','cap','fastener','drain')):
        width = getattr(r,'span_mm',12.)
        height = getattr(r,'fore_aft_mm',width)
        blocks.append([*xy(r,side),width/2000+.006,height/2000+.006])
    if face<0:
        blocks.extend([[side*2.535,.231,.105,.18],[*spec.pitot_xy,.032,.053]])
    center,radius = np.split(np.array(blocks),2,axis=1)
    xs = np.linspace(.575,5.18,78)
    limit = lower_depth if face<0 else depth
    limits = [bank(u,limit(u,u<BREAK),face)[1] for u in xs]
    tip_limit = surface(5.28,[-1,1])[:,1].max()+.021
    for r in records(side,face,('rivet','lap','joint')):
        a,b = xy(r,side),np.array([side*INCH*r.WS1_in,r.y1_m])
        # A local measured sump pattern overrides the nominal pitches.
        if r.id.startswith('sump-'):
            continue
        step = getattr(r,'pitch_mm',41)*.001 if r.kind=='rivet' else .019
        # 0455 resolves the reflected edge of the aft lap separately
        # from the doubler fasteners. Carry the offset into the return.
        if face > 0 and r.id in ("u-aft-lap0", "u-aft-lap1"):
            a[1] -= .008
            b[1] -= .008 if r.id.endswith("0") else 0.
        # Meet the measured aft lap at the actual station. The aft
        # edge moves 8 mm at the break and runs out to zero at the tip.
        if face > 0:
            if r.id == "u-joint70.875":
                b[1] = np.interp(abs(b[0]),[.600075,2.5527],[-.57916,-.59566])
            elif r.id in ("u-boot","u-aftjoint100.5"):
                a[1] = np.interp(abs(a[0]),[.600075,2.5527],[-.57916,-.59566])
        pts = np.linspace(a,b,max(2,round(np.linalg.norm(a-b)/step)+1))
        mask = (((pts[:,None]-center)/radius)**2).sum(2).min(1)>1.
        x,y = pts.T
        mask &= ~((x< -lights.landing_x[0])&(x> -lights.aperture_x[1])&(y>.40))
        # Stop fixed rows at the corresponding fold, clear of the slots.
        mask &= (abs(x)>5.19) | (y>np.interp(abs(x),xs,limits)+.006)
        mask &= (abs(x)<5.19) | (y>tip_limit)
        # The fastener clearance envelope exceeds the actual skin cut.
        # Meet the circular inspection rim at 510/610DB. At 510EB the
        # fore lap clears the hole by 1 mm and only the rib joint stops.
        if r.id == "l-fore-lap0":
            left, right = np.searchsorted(abs(x), [.653, .82])
            chord = np.sqrt(.0944**2 - (y[0] - .150)**2)
            x[left-1], x[right] = side * (.7366 + np.array([-chord,chord]))
            mask |= (abs(x) > 1.73) & (abs(x) < 1.85)
        elif r.id == "l-joint70.875" and side < 0:
            y[np.flatnonzero(mask)[0]] = .119 - np.sqrt(.070**2 - (abs(x[0]) - 1.784)**2)
        yield r,pts,mask


def install(assembly):
    """Use the final, already pierced host for mounted heads and sheet edges."""
    from skin_rivets import lap
    host = Cast(assembly.meshes['Airframe/HighWingTrim'],2)
    services = assembly.group('Airframe/WingServices','wing_hardware')
    group = assembly.group('Airframe/Rivets','wing_hardware')
    for s,hand in ((-1,'Left'),(1,'Right')):
        heads = Fasteners(group('Enamel','Wing'+hand))
        for face in (-1,1):
            edge = (services('PaintLap','UpperSkinJoints') if face>0
                    else services('PaintLap','SparLaps'))
            # Adjacent grid cells can still put two rolled rims on one seat.
            # The surveyed lower spar heads have priority at row crossings.
            used = set()
            cells = {}
            def register(q):
                cells.setdefault(tuple(np.floor(q/.005)), []).append(q)
            if face < 0:
                spar = assembly.meshes['Airframe/Rivets/Spar'+hand]
                for ring in spar.points:
                    register(ring[:8,:2].mean(0))
            for row,pts,ok in routes(s,face):
                if row.kind=='rivet':
                    for q in pts[ok]:
                        # 0431 and 0478 show the spar pattern alone here.
                        # Stop nominal rib runs before the surveyed doublets.
                        if s < 0 and face < 0 and -1.06 < q[0] < -.78 and -.56 < q[1] < -.45:
                            continue
                        key = tuple(np.round(q/.006))
                        if key in used:
                            continue
                        i,j = np.floor(q/.005)
                        if any(np.linalg.norm(p-q) < .0047
                               for u in (i-1,i,i+1) for v in (j-1,j,j+1)
                               for p in cells.get((u,v), ())):
                            continue
                        place = heads.flush if face>0 else heads.head
                        place(*host.seat(q,face))
                        register(q)
                        used.add(key)
                    continue
                if row.y0_m>.35:
                    # The cap seam rolls around the nose with the section.
                    ok &= pts[:,1] < (.325 if row.id.endswith('23.625') else row.y0_m-.003)
                for a,b in np.diff(np.r_[False,ok,False].astype(int)).nonzero()[0].reshape(-1,2):
                    if b-a>=2:
                        lap(edge,host,face,pts[a],pts[b-1],.65 if face>0 else .48,.029)
        for r in records(s,1,('fastener',)):
            # Two dark edges in 0454 resolve to one annulus in 0455.
            p,n = host.seat(xy(r,s),1)
            services('BrakeSteel','DoublerScrews').revolve(p,n,[
                (-.001,.010),(.0008,.010),(.0011,.0092),(.0011,.005),(-.001,.005)
            ],16,True)
            services('Enamel','DoublerHeads').bar(p-.001*n,p+.002*n,.005,12)
