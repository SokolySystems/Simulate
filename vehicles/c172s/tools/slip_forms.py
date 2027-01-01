"""The two clear document covers by the left pedals in 0406, 1831–1833.

One chart carries the blue vinyl, folds, stitching and papers. Locations
are in mm on the uninstalled cabin tool. The dark film is the combination
of a clear layer and the backing seen through it. Its edge has thickness.
"""

import numpy as np

from paperwork import line, bar
from surfaces import X, Z, unit, triangles, retaining_screw


def rules(near):
    """Represent lines of type by short runs of ink. Omit names, signatures and numbers."""
    head = "STANDARD AIRWORTHINESS CERTIFICATE" if near else "REGISTRATION NOT TRANSFERABLE"
    span = .595 if near else .445
    art = [*line(head, .5-span/2, .069, span, .041),
           *line("SIMULATION", .046, .937, .133, .021)]
    # The visually dominant differences are the divided upper strip
    # on the aft slip and the tall rectangular field on the forward one.
    def rule(x1, x2, y, height=.0019):
        art.append(bar(x1, y, x2-x1, height))

    def stem(x, y1, y2):
        art.append(bar(x,y1,.002,y2-y1))

    def text(x, y, width, seed, size=.0064):
        # Broken strokes keep the density and ragged right edges at
        # a distance, without encoding the original entries.
        j = seed
        while width > .006:
            length = min(.006 + .003*((19*j+seed)%6),width)
            rule(x,x+length,y,size*(.68+.145*(j%4)))
            x += length+.0039
            width -= length+.0039
            j += 1
    text(.234, .033, .53, 5)
    if near:
        for y in (.129,.304,.553,.627,.796,.855,.899):
            rule(.034,.961,y)
        for i, (start,end) in enumerate(zip((.035,.232,.47,.634,.801),(.232,.47,.634,.801,.955))):
            if i:
                stem(start,.129,.304)
            text(start+.012,.149,end-start-.026,i)
            text(start+.022,.226,.62*(end-start),i,.019)
        for j, y in enumerate((.325,.351,.384,.413,.433,.46,.488,.51,.53,.57,.661,.698,.731,.755)):
            text(.05+.033*(j%3),y,.87-(j%4)*.053,j)
        for x in (.183,.72,.855):
            stem(x,.796,.899)
        for i in range(4):
            text(.044+.211*i,.815,.121,i)
            text(.044+.211*i,.873,.149,i,.013)
        text(.232,.945,.46,1)
    else:
        for y in (.145,.222,.331,.423,.792,.91):
            rule(.053,.943,y)
        for x in (.053,.943):
            stem(x,.145,.91)
        for x in (.575,.749):
            stem(x,.222,.423)
        stem(.104,.423,.792)
        for j, y in enumerate((.169,.244,.292,.35,.383,.82,.85,.874)):
            text(.075,y,.816,j)
        for j in range(5):
            text(.122,.457+.044*j,.376-.051*(j%3),3*j,.009)
        for j in range(8):
            rule(.074,.084,.449+.039*j,.021)
    return head+"\nFORM\nMODEL\nSIMULATION", np.vstack(art)


def form(assembly, at, near, us, top, bottom):
    """Make one printed strip that follows the vinyl, ordered for atlas sizing."""
    title, art = rules(near)
    name = "Cabin/Lining/Documents/" + ("Airworthiness" if near else "Registration")
    material = "SlipInk" if near else "CardInk"
    assembly.metadata[name] = material, "display_surface", (), title
    u = (us-us[0])/(us[-1]-us[0])
    uv = np.array([(a,b) for a in u for b in (0.,1.)])
    # Bottom left first, then bottom right, top right, top left.
    order = [1,len(uv)-1,len(uv)-2,0,*range(2,len(uv)-2)]
    points = [at(x,v,.762) for x in us for v in (top,bottom)]
    i = np.arange(0,len(uv)-2,2)
    faces = triangles(i,i+1,i+3,i+2)
    assembly.meshes[name].add(np.array(points)[order], np.argsort(order)[faces])
    assembly.outlines[name] = art
    assembly.uvs[name] = [tuple(p) for p in uv[order]]


def cover(assembly, part, near):
    """Pilot sees the rear certificate over the front sleeve's folded end."""
    if near:
        # Window corners, followed by the four outer bounds of the holder.
        a,b,c,d = [(476.,-182.),(636.,-161.),(677.,-294.),(494.,-305.)]
        left, right, top, base = .022, .882, .158, .970
        lip = np.array([[405,-144],[690,-101],[749,-347],[432,-353]])
    else:
        a,b,c,d = [(766.,-154.),(1002.,-158.),(975.,-317.),(762.,-322.)]
        left, right, top, base = .182, .804, .229, .963
        lip = np.array([[651,-91],[995,-111],[997,-343],[729,-357]])

    def at(u,v,h=0.):
        y,z = ((1-v)*((1-u)*np.array(a)+u*np.array(b)) +
               v*((1-u)*np.array(d)+u*np.array(c)))
        # The two pockets curve independently. The second one comes
        # inboard as the firewall narrows, behind the left toe pad.
        x = (-422.1 + 3.2*u if near else
             -431.5 + 34.5*u + (11.-18.7*u)*v)
        if not near:
            z += (3.*(1.-u) - 4.85*np.sin(np.pi*u))*(1.-v)
        x += (6.3 if near else 3.4)*np.sin(np.pi*u)
        return .001*np.array([x+h,y,z])

    us = np.r_[0.,np.linspace(left,right,9),1.]
    card, welt, stitch = [], [], []
    for u in np.r_[-.4,us,1.4]:
        root, tip, toe, heel = lip
        v = np.clip(u,0.,1.)
        start = at(v,0.,-1.16)
        end = at(v,1.,-1.16)
        if u < 0 or u > 1:
            ys = [root,heel] if u<0 else [tip,toe]
            px = (-434. if near else -439.) if u < 0 else (-428. if near else -395.1)
            p,q = [.001*np.r_[px,yz] for yz in ys]
            start,end = p+.22*(q-p),q-.18*(q-p)
            if not near and u>1:
                start=.001*np.array([-394.35,1006,-159.])
                end=.001*np.array([-402.,992.,-317.])
        else:
            p,q = start.copy(),end.copy()
            p[1:] = .001*((1-u)*(root+.27*(tip-root)) + u*(tip-.20*(tip-root)))
            q[1:] = .001*((1-u)*(heel+.19*(toe-heel)) + u*(toe-.18*(toe-heel)))
            if not near:
                # Continuous rolled upper edge around the screw and
                # return at the firewall (1833, backed by 0406).
                y = 742+226*u
                z = np.interp(y,[742,790,877,924,935,952,968],[-73,-61,-52,-45,-45,-54,-73])
                p = .001*np.array([-421.6+.12*(y-920), y, z])
                q[1:] = .001*np.array([749+229*u,-353+8*u])
        if near:
            p -= .0021*X
        shoulder = p+.45*(start-p)+.00145*X
        if not near and 0<=u<=1:
            # The screw bears on this flat. Bend the vinyl below it,
            # behind the heat-welded perimeter of the clear window.
            for q0 in (p,shoulder):
                q0[0] = -.4216+.12*(q0[1]-.920)-.125*(q0[2]+.058)
        welt.append(p)
        stitch.append(shoulder+.0002*X)
        run = np.array([p,shoulder,start,end,q])
        card.append(np.vstack((run,run[::-1]-.003*X)))
    part("Pocket","SlipPockets").brow(np.array(card), hard_sides=True, parallel_back=True)
    part("Retainer" if near else "Pocket",
         "PocketWelts" if near else "PocketRoll").sweep(welt,.00175,Z,8)
    if near:
        part("Thread","WeltSeam").sweep(stitch,.00032,X,4)
    else:
        normal = unit(np.array([1.,-.12,.125]))
        retaining_screw(part, [-.42184,.918,-.058], normal, .00395, seated=True, head="SatinNickel")

    def layer(mesh, axis, v0, v1, h, depth, torn=False):
        strips = []
        for i,u in enumerate(axis):
            nick = (0.,.005,-.004,.009,-.006,.004,.008,-.005,0.)[i] if torn else 0.
            strips.append([at(u,v,t) for v,t in [(v0,h),(v1+nick,h),
                                                  (v1+nick,h-depth),(v0,h-depth)]])
        mesh.brow(np.array(strips),hard_sides=True,parallel_back=True)

    layer(part("WindowVinyl","PouchFilm"),us,0.,1.,0.,1.16)
    layer(part("CoveredSheet","Certificates"),us[1:-1],top,base,.56,.56)
    layer(part("AgedSheet","Patina"),us[1:-1],base,base+.018,.52,.52,True)
    if not near:
        layer(part("CoveredSheet","UnderLeaf"),np.linspace(left+.032,right-.153,6),
              top-.027,top,.31,.31)
    form(assembly, at, near, us[1:-1], top, base)
    part("VinylLip","Binding").sweep([at(u,.008,.47) for u in us], .00086,Z,7)
    for i in (0.,1.):
        part("Thread","PocketPiping").sweep([at(i, v, .05) for v in (0., 1.)], .00084, Z, 6)
    if near:
        part("Thread","PocketPiping").sweep([at(u,-.019,.12) for u in us], .00121, Z, 6)
    stitches(part, at, near)


def stitches(part, at, near):
    """Each end disappears into the vinyl seam, leaving an arched thread."""
    border = part("Thread", "Stitching")
    for i in range(4):
        n = (23 if i%2 else 31) if near else (25 if i%2 else 36)
        for j in range(n):
            points = []
            for along, inset in ((.1,.005),(.1,.011),(.73,.011),(.73,.005)):
                u = (j+along)/n
                uv = [(u,inset),(1-inset,u),(1-u,1-inset),(inset,1-u)][i]
                points.append(at(*uv,.78))
            a,b,c,d = points
            start,end = (a+b)*.5,(c+d)*.5
            along,width = unit(end-start),unit(b-a)
            normal = unit(np.cross(along,width))
            centre = (start+end)/2 -.00024*X
            rim = [centre+.00042*v for v in (width,normal,-width,-normal)]
            faces = [(j,(j+1)%4,4) for j in range(4)] + [((j+1)%4,j,5) for j in range(4)]
            border.add(rim+[end-.00106*X,start-.00106*X],faces)
