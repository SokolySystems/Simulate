"""Keep each screw rigid through skin loft changes, including its recessed drive."""

from collections import Counter
from functools import lru_cache

import numpy as np
from skin_mesh import _stud
from surfaces import Mesh, Z, unit


@lru_cache(None)
def template(radius, recessed):
    mesh = Mesh()
    _stud(mesh, np.zeros(3), Z, radius, recessed)
    p = np.vstack(mesh.points)
    return p - p.mean(axis=0), np.vstack(mesh.normals)


def restore(meshes):
    """Fit the whole fastener to its transported position before face compaction.

    Partial fairings can shear a shoulder by a different amount from its
    cap. Rotate the complete head about the transported centroid, retaining
    the phase of the drive. Leave already rigid and resurveyed seats alone.
    """
    from skin_mesh import Cast
    bowl = Cast(meshes["Airframe/NoseBowl/WhitePaint"], 1)
    fin = Cast(meshes["Airframe/Fin"])
    changed = Counter()
    largest = 0.
    for path, mesh in meshes.items():
        if not getattr(mesh, "turned_heads", None):
            continue
        points, normals = np.vstack(mesh.points), np.vstack(mesh.normals)
        cuts = np.cumsum([len(v) for v in mesh.points])[:-1]
        for start, end, radius, recessed in mesh.turned_heads:
            ref, normal = template(radius, recessed)
            dst = points[start:end]
            centre = dst.mean(0)
            u, _, v = np.linalg.svd(ref.T @ (dst-centre))
            rotation = u @ v
            target = ref @ rotation + centre
            upper_lip = path.endswith("NoseBowl/Fasteners") and centre[2]>.135
            upright = path.endswith(("/FilletBolts","/FinBolts"))
            if upper_lip or upright:
                # The four upper heads are above the intake lip. Register
                # to the rolled skin, holding their frontal XZ stations.
                first, second = target[:16].mean(0), target[16:32].mean(0)
                seat = first + .0019*unit(second-first)
                if upper_lip:
                    point, axis = bowl.seat(seat[[2,0]],1)
                else:
                    point, axis = fin.seat(seat[1:],np.sign(seat[0]))
                placed = Mesh()
                _stud(placed,point,axis,radius,recessed)
                target = np.vstack(placed.points)
                normal = np.vstack(placed.normals)
                rotation = np.eye(3)
            error = np.max(np.linalg.norm(dst-target, axis=1))
            if np.linalg.det(rotation) < 0 or error > .004:
                raise ValueError(f"Unexpected screw topology on {path} at {start}, {error:g} m")
            if error > .0000005:
                dst[:] = target
                normals[start:end] = normal @ rotation
                largest = max(largest, error)
                changed[path] += 1
        if path in changed:
            mesh.points = np.split(points, cuts)
            mesh.normals = np.split(normals, cuts)
    print(f"Rigid screw heads restored {sum(changed.values())}, maximum change {1000*largest:.4f} mm")


def rivets(meshes):
    """Reseat both tail rows after the fin, root and post have been formed.

    The survey fixes YZ on the fin and XY on the stabilizer. Casting through
    the outside wall of the finished sheet avoids both the open post return
    and stale positions from the pre-survey loft. Preserve the survey pitch.
    """
    from skin_mesh import Cast, Fasteners

    fin = Cast(meshes["Airframe/Fin"])
    stabilizer = Cast(meshes["Airframe/Stabilizer"], 2)
    lip = Cast(meshes["Airframe/TailServices/StabilizerLip"], 2)
    errors = []
    for name in ("Tail","FinBase"):
        mesh = meshes["Airframe/Rivets/"+name]
        points = np.vstack(mesh.points).reshape(-1,25,3)
        normals = np.vstack(mesh.normals).reshape(points.shape)
        formed = Mesh()
        row = Fasteners(formed)
        for head, normal in zip(points, normals):
            centre = head[24] - .00012*normal[24]
            if centre[2] < .42:
                side = np.sign(normal[24,2])
                chart = stabilizer
            else:
                side = np.sign(centre[0])
                chart = fin
            # The upper row continues from the spar onto the fixed
            # return above the elevator. Use the outer of the two sheets.
            hosts = (stabilizer,lip) if chart is stabilizer and side>0 else (chart,)
            hits = []
            for host in hosts:
                try:
                    hits.append(host.seat(centre[chart.pair],side))
                except ValueError:
                    continue
            if not hits:
                raise ValueError(f"No {name} sheet at {centre}")
            pos, up = max(hits,key=lambda hit:side*hit[0][chart.axis])
            if up[chart.axis]*side < .2 or up@normal[24] < .25:
                raise ValueError(f"Invalid {name} seat {centre} -> {pos} normal {up}")
            errors.append(np.linalg.norm(centre-pos))
            row.head(pos,up)
        mesh.points = [np.vstack(formed.points)]
        mesh.normals = [np.vstack(formed.normals)]
    print(f"Tail rivets seated {len(errors)}, maximum shift {1000*max(errors):.4f} mm")
