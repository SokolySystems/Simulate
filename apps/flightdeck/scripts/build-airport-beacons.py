#!/usr/bin/env python3
"""Fetches surveyed FAA airport rotating beacon coordinates (`AM_Beacon`) into bundled JSON."""

from __future__ import annotations

import json
import sys
import urllib.parse
import urllib.request

FEATURE_QUERY_URL = (
    "https://services6.arcgis.com/ssFJjBXIUyZDrSYZ/arcgis/rest/services/"
    "AM_Beacon/FeatureServer/0/query"
)


def fetch_beacons() -> list[dict[str, object]]:
    beacons: list[dict[str, object]] = []
    offset = 0
    page_size = 1000
    while True:
        params = urllib.parse.urlencode(
            {
                "where": "1=1",
                "outFields": "FAA_ID,ICAO_ID,BCN_TYPE,DESIGNATOR",
                "outSR": "4326",
                "resultOffset": str(offset),
                "resultRecordCount": str(page_size),
                "f": "json",
            }
        )
        req = urllib.request.Request(
            f"{FEATURE_QUERY_URL}?{params}",
            headers={"User-Agent": "SokolyEFB/0.4 (build-airport-beacons)"},
        )
        with urllib.request.urlopen(req, timeout=20) as resp:
            payload = json.loads(resp.read().decode("utf-8"))
        features = payload.get("features") or []
        for feat in features:
            attrs = feat.get("attributes") or {}
            geom = feat.get("geometry") or {}
            lon = geom.get("x")
            lat = geom.get("y")
            if not isinstance(lat, (int, float)) or not isinstance(lon, (int, float)):
                continue
            if not (-90.0 <= lat <= 90.0 and -180.0 <= lon <= 180.0):
                continue
            faa_id = str(attrs.get("FAA_ID") or "").strip().upper()
            icao_id = str(attrs.get("ICAO_ID") or "").strip().upper()
            bcn_type = str(attrs.get("BCN_TYPE") or "").strip().upper()
            if not faa_id and not icao_id:
                continue
            entry: dict[str, object] = {
                "faa_id": faa_id,
                "icao_id": icao_id,
                "lat": round(float(lat), 6),
                "lon": round(float(lon), 6),
            }
            if bcn_type:
                entry["bcn_type"] = bcn_type
            beacons.append(entry)
        if not payload.get("exceededTransferLimit") or len(features) < page_size:
            break
        offset += len(features)

    beacons.sort(key=lambda b: (str(b.get("icao_id") or b.get("faa_id")), float(b["lat"]), float(b["lon"])))
    return beacons


def main() -> int:
    if len(sys.argv) != 2:
        print(f"usage: {sys.argv[0]} <output.json>", file=sys.stderr)
        return 2
    out_path = sys.argv[1]
    beacons = fetch_beacons()
    if len(beacons) < 100:
        raise RuntimeError(f"Expected >= 100 FAA AM_Beacon records, got {len(beacons)}")
    doc = {
        "source": "FAA AIS AM_Beacon FeatureServer",
        "count": len(beacons),
        "beacons": beacons,
    }
    with open(out_path, "w", encoding="utf-8") as f:
        json.dump(doc, f, separators=(",", ":"))
    print(f"Wrote {len(beacons)} surveyed FAA airport beacons -> {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
