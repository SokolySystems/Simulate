"""Regression cases for dense and shared cabin lighting."""

import unittest

import numpy as np
from cabin_probes import leader_count, receivers
from pxr import Sdf, Usd, UsdGeom


class CabinProbes(unittest.TestCase):
    def test_quantization(self):
        """Both signs of a half cell round out. Normals split a coincident hard edge."""
        p = np.array([[x/96, 0, 0] for x in (0, .49, .5, -.5, 0)])
        n = np.array([(0, 0, 1)]*4 + [(0, 1, 0)])
        self.assertEqual(leader_count(p, n, True), 4)
        self.assertEqual(leader_count(p, n, False), 5)

    def test_separate_parts(self):
        """Two parts at the same local coordinates share no leaders across the hinge."""
        stage = Usd.Stage.CreateInMemory()
        totals = []
        for path in ("/Left", "/Right", "/Screen"):
            mesh = UsdGeom.Mesh.Define(stage, path)
            mesh.CreatePointsAttr([(0, 0, 0), (.001, 0, 0)])
            mesh.CreateNormalsAttr([(0, 0, 1)]*2)
            prim = mesh.GetPrim()
            prim.CreateAttribute("sim:partRole", Sdf.ValueTypeNames.Token).Set("display_surface")
            totals.append(receivers(prim, True))
        self.assertEqual(totals, [(2, 1), (2, 1), (0, 0)])


if __name__ == "__main__":
    unittest.main()
