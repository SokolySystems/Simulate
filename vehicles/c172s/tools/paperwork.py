"""Pilot-side paper, including the creased pocket in 1831 and 1834.

Draw the page number and heading on the exposed edge. The printed fields
are strokes without pilot instructions, personal details or signatures.
All positions are local to the survey fixture before cabin installation.
"""

import numpy as np

from surfaces import X, Y, Z, unit
from trim_section import section


NUMBER = "5\nNORMAL TAKEOFF"
PATH = "Cabin/Lining/Cards"
ORIGIN = np.array([-.469, .452, .175])
ALONG = unit(Y + .191*Z - .021*X)
VERTICAL = unit(np.cross(X, ALONG))
FACE = np.cross(ALONG, VERTICAL)


def point(right, up, depth):
    """Card-local dimensions in millimetres with depth positive into the cabin."""
    return ORIGIN + .001*(right*ALONG + up*VERTICAL + depth*FACE)


def holder(assembly):
    """The lower edge bears on the ledge. The hook tabs are behind the holder."""
    part = assembly.group(PATH)
    axes = ALONG, -FACE, VERTICAL
    for x in (24., 67.):
        part("HolderPaper", "Tabs").box(point(x, 87, -19.), (.009, .023, .015),
                                      .002, 2, axes, .0008)
    part("CoveredSheet", "Board").box(point(45., 77., -5.5), (.093, .005, .154),
                                       .0022, 3, axes, .00094)
    part("CoveredSheet", "TabsLiner").box(point(44., 107.65, .45),
                                              (.083, .0069, .0015), .00048, 2, axes)
    # Offset leaves on the open end. Each has its own top edge and colour.
    for i, (u, v, h) in enumerate(((2, 174, 1.5), (1, 172, -1.4), (3, 171, .2),
                                    (2, 169.3, -1.2), (1, 166.6, 0.))):
        sheet = part("CardFibre" if i%2 == 0 else "CoveredSheet", "Leaves" + str(i%2))
        angle = unit(ALONG + .001*h*VERTICAL)
        normal = np.cross(FACE, angle)
        middle = point(44.+u, v-29., -2.28 + i*1.26)
        sheet.box(middle, (.0875, .00122, .058), .0015, 2, (angle,-FACE,normal), .00021)
    # The front leaf is flat behind the folded tape at the mouth.
    name = PATH + "/Index"
    assembly.display(name, np.zeros(3), .084, .036, NUMBER)
    assembly.meshes[name].points[0][:] = [point(x, z, 3.49) for x,z in
                                         ((3,129), (87,129), (87,165), (3,165))]
    assembly.meshes[name].normals[0][:] = FACE
    assembly.metadata[name] = "CardFibre", "display_surface", (), NUMBER
    assembly.outlines[name] = index()
    sleeve(part)


def lip(x):
    """Irregular inside of the worn binding, descending near the folded corner."""
    return np.interp(x, [0., 6., 11., 16., 27., 52., 63., 70., 82., 92.],
                     [132., 124., 121., 125., 128., 126., 130., 127., 127., 131.])


def sleeve(part):
    """Folded paper sleeve. The two end seams turn back toward the backing."""
    fields, hem, binding = [], [], []
    for x in (0, 1.7, 4.6, 7, 11, 14, 21, 31, 52, 65, 74, 83, 89, 92):
        s = x/92
        h = lip(x)
        bow = 2.7*np.sin(np.pi*s)
        crest = 1.6*np.sin(x*.45) + 1.22*np.sin(x*.9)
        end = np.interp(x,[0.,3.,88.,92.],[2.6,0.,0.,3.])
        roll = np.interp(x,[0.,2.,8.,82.,89.,92.],[-2.,0.,.8,.8,.1,-2.])
        top = max(5.62,6.7 + .47*crest + roll)
        fields.append([point(x,z,d) for z,d in [
            (end,-4), (end,1.4), (end+1.,2.9+roll), (end+4.,3.3+roll),
            (80., 4.1+roll+bow), (103.,5.45+.28*roll+.47*bow), (h-9.,5.62+.21*roll-.18*crest),
            (h-3.,top-.3), (h,top), (h,top-.89), (h-4.,4.1), (103.,3.9), (99.,-3.9)]])
        hem.append(point(x,h-.26,top-.08))
        binding.append(point(x,h-3.4,top+.05))
    section(part("HolderPaper", "Envelope"), fields)
    part("CoveredSheet", "Fold").sweep(hem,.00068,X,6)
    part("AgedSheet", "FoldSeam").sweep(binding,.00032,X,5)
    # Turned over flap along the outboard edge in 1834.
    part("CoveredSheet", "Ear").sweep([point(x,z,d) for x,z,d in
        [(4,126,6), (10,119,6.8), (18,123,7), (32,122.5,7.1)]], .00076,X,6)


def bar(x, y, width, height):
    """Paired contour ends for a printed rule."""
    p = np.array([[x,y], [x+width,y], [x+width,y+height], [x,y+height]])
    return np.stack([p, np.roll(p,-1,axis=0)],axis=1).reshape(-1,2)


def line(text, x, y, width, height):
    """Draw one heading with the same alphabet used for the panel markings."""
    from panel_print import GLYPHS, outline

    pitch = [GLYPHS[ch][0]+3. for ch in text]
    scale = width/(sum(pitch)-3.)
    for ch, step in zip(text, pitch):
        if ch != ' ':
            yield outline(ch, 0.)*[scale, height/20.] + [x, y]
        x += scale*step


def index():
    """Heading and rules of the laminated insert, upper left at (0, 0)."""
    ink = [*line("5", .476, .014, .044, .162),
           *line("NORMAL TAKEOFF", .041, .225, .42, .084)]
    for y in (.190, .335):
        ink.append(bar(.023,y,.954,.0076))
    for i, word in enumerate(("THROTTLE", "ELEVATOR", "CLIMB", "FLAPS")):
        y = .395 + i*.14
        w = .024*len(word)
        ink.extend(line(word, .039, y, w, .07))
        for j in range(4):
            ink.append(bar(.751+.05*j, y+.006*(j%2), .031, .022))
        ink.append(bar(.047+w, y+.034, .680-w, .0048))
    return np.vstack(ink)
