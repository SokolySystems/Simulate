"""Extract the cabin crown sections and trim datums from the skin handoff in metres."""

import json
from pathlib import Path

import numpy as np

DESIGN = Path(__file__).resolve().parents[1] / "design"


def install(source):
    """Keep the published loops intact and the front crown envelope on its native Y grid."""
    data = json.loads((source / "openings.json").read_text())
    grid = json.loads((source / "grid.json").read_text())
    crown = sorted((float(y), max(r["z"] for r in course if r["x"] > .42))
                   for y, course in grid.items() if .08 <= float(y) <= .36)
    (DESIGN / "station_openings.json").write_text(json.dumps(data, indent=1) + "\n")
    (DESIGN / "cabin_crown.json").write_text(json.dumps(crown, indent=1) + "\n")


def header():
    """Lower the trim lip from the centre retainer and carry it aft by its formed depth."""
    data = json.loads((DESIGN / "station_openings.json").read_text())
    edge = np.asarray(data["header"])
    # The fascia is registered by the visor track and its seam in
    # 0403–0405. The retainer height sets the length of the upstand.
    y = edge[len(edge)//2, 1] - .002
    z = min(.812, edge[len(edge)//2, 2] - .018)
    stations, ceiling = np.array(json.loads((DESIGN / "cabin_crown.json").read_text())).T
    return np.array([0., y, min(z, np.interp(y-.031, stations, ceiling)-.012)])


if __name__ == "__main__":
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path, help="Directory containing grid.json and openings.json")
    install(parser.parse_args().source)
