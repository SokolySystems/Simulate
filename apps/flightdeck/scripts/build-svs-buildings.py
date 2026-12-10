#!/usr/bin/env python3
"""Builds tiered SVS 3D extruded building PMTiles from Overture Maps GeoParquet partitions."""

from __future__ import annotations

import argparse
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import tempfile
import urllib.parse
import urllib.request

DEFAULT_RELEASE = "2026-11-18.0"
DEFAULT_BBOX = (-74.85, 40.35, -73.45, 41.20)  # NJ/NYC/Long Island corridor (~80 x 55 NM)
DEFAULT_CACHE_DIR = os.path.expanduser(f"~/Flightbag/data/cache/overture/{DEFAULT_RELEASE}")

# Major + GA airports in the NJ/NYC corridor for 5 NM (~9,260 m) terminal/hangar inclusion.
AIRPORTS_NJ_NYC = [
    ("KEWR", 40.6925, -74.1687),
    ("N51", 40.5831, -74.7367),
    ("KTEB", 40.8501, -74.0608),
    ("KLGA", 40.7772, -73.8726),
    ("KJFK", 40.6413, -73.7781),
    ("KMMU", 40.7994, -74.4149),
    ("KCDW", 40.8752, -74.2814),
    ("KSMQ", 40.6259, -74.6703),
    ("KLDJ", 40.6174, -74.2446),
    ("KFRG", 40.7288, -73.4134),
    ("KHPN", 41.0670, -73.7076),
    ("KTTN", 40.2767, -74.8135),
    ("KBLM", 40.1869, -74.1249),
]


def ensure_duckdb():
    try:
        import duckdb  # noqa: F401
    except ImportError:
        uv_bin = shutil.which("uv") or os.path.expanduser("~/.local/bin/uv")
        if uv_bin and os.path.exists(uv_bin):
            os.execv(uv_bin, [uv_bin, "run", "--with", "duckdb", "python3", *sys.argv])
        raise


def find_overture_partitions(release: str, kind: str, bbox: tuple[float, float, float, float]) -> list[str]:
    w, s, e, n = bbox
    base = f"https://stac.overturemaps.org/{release}/buildings/{kind}/collection.json"
    with urllib.request.urlopen(base, timeout=20) as resp:
        col = json.loads(resp.read().decode("utf-8"))
    hrefs = [
        urllib.parse.urljoin(base, link["href"])
        for link in col.get("links", [])
        if link.get("rel") == "item"
    ]

    def check_item(url: str) -> str | None:
        with urllib.request.urlopen(url, timeout=20) as resp:
            doc = json.loads(resp.read().decode("utf-8"))
        b = doc.get("bbox")
        if not b or len(b) < 4:
            return None
        if b[0] <= e and b[2] >= w and b[1] <= n and b[3] >= s:
            aws = (doc.get("assets") or {}).get("aws") or {}
            return aws.get("href")
        return None

    with concurrent.futures.ThreadPoolExecutor(max_workers=24) as pool:
        urls = [u for u in pool.map(check_item, hrefs) if u]
    return sorted(urls)


def download_parquet_files(urls: list[str], kind: str, cache_dir: str) -> list[str]:
    dest_dir = os.path.join(cache_dir, kind)
    os.makedirs(dest_dir, exist_ok=True)
    paths: list[str] = []
    for url in urls:
        name = os.path.basename(urllib.parse.urlparse(url).path)
        local_path = os.path.join(dest_dir, name)
        if not os.path.exists(local_path) or os.path.getsize(local_path) == 0:
            tmp_path = f"{local_path}.part"
            print(f"Downloading {kind}/{name}...", file=sys.stderr, flush=True)
            subprocess.run(
                ["/usr/bin/curl", "-fSL", "--retry", "3", "-C", "-", "-o", tmp_path, url],
                check=True,
            )
            os.replace(tmp_path, local_path)
        else:
            print(f"Using cached {kind}/{name}", file=sys.stderr, flush=True)
        paths.append(local_path)
    return paths


def airport_proximity_sql(lon_expr: str, lat_expr: str, radius_m: float = 9260.0) -> str:
    r2 = radius_m * radius_m
    terms = []
    for _, alat, alon in AIRPORTS_NJ_NYC:
        cos_lat = 0.758  # cos(40.7 deg)
        terms.append(
            f"(pow(({lat_expr} - {alat}) * 111320.0, 2) + "
            f"pow(({lon_expr} - {alon}) * 111320.0 * {cos_lat}, 2) <= {r2})"
        )
    return "(" + " OR ".join(terms) + ")"


def build_pmtiles(
    out_pmtiles: str,
    bbox: tuple[float, float, float, float],
    release: str,
    cache_dir: str,
    clean_cache: bool,
) -> None:
    import duckdb

    w, s, e, n = bbox
    print(f"Resolving Overture {release} partitions for bbox {bbox}...", flush=True)
    building_urls = find_overture_partitions(release, "building", bbox)
    part_urls = find_overture_partitions(release, "building_part", bbox)
    if not building_urls:
        raise RuntimeError(f"No Overture building partitions found intersecting bbox {bbox}")
    print(
        f"Found {len(building_urls)} building partition(s) and {len(part_urls)} building_part partition(s)",
        flush=True,
    )

    building_files = download_parquet_files(building_urls, "building", cache_dir)
    part_files = download_parquet_files(part_urls, "building_part", cache_dir) if part_urls else []

    con = duckdb.connect()
    con.execute("INSTALL spatial; LOAD spatial; SET geometry_always_xy = true;")

    cols_b = {
        row[0]
        for row in con.execute(
            "DESCRIBE SELECT * FROM read_parquet(?)", [building_files[:1]]
        ).fetchall()
    }
    cols_p = (
        {
            row[0]
            for row in con.execute(
                "DESCRIBE SELECT * FROM read_parquet(?)", [part_files[:1]]
            ).fetchall()
        }
        if part_files
        else set()
    )

    def opt_col(cols: set[str], name: str, cast_sql: str, default_sql: str) -> str:
        return f"CAST({name} AS {cast_sql})" if name in cols else default_sql

    b_height = f"COALESCE({opt_col(cols_b, 'height', 'DOUBLE', 'NULL')}, {opt_col(cols_b, 'num_floors', 'DOUBLE', 'NULL')} * 3.5)"
    b_min_h = f"COALESCE({opt_col(cols_b, 'min_height', 'DOUBLE', 'NULL')}, {opt_col(cols_b, 'min_floor', 'DOUBLE', 'NULL')} * 3.5, 0.0)"
    b_has_parts = opt_col(cols_b, "has_parts", "BOOLEAN", "false")
    b_class = opt_col(cols_b, "class", "VARCHAR", "NULL")
    b_prox = airport_proximity_sql("0.5 * (bbox.xmin + bbox.xmax)", "0.5 * (bbox.ymin + bbox.ymax)")

    part_union = ""
    if part_files:
        p_height = f"COALESCE({opt_col(cols_p, 'height', 'DOUBLE', 'NULL')}, {opt_col(cols_p, 'num_floors', 'DOUBLE', 'NULL')} * 3.5)"
        p_min_h = f"COALESCE({opt_col(cols_p, 'min_height', 'DOUBLE', 'NULL')}, {opt_col(cols_p, 'min_floor', 'DOUBLE', 'NULL')} * 3.5, 0.0)"
        p_prox = airport_proximity_sql("0.5 * (bbox.xmin + bbox.xmax)", "0.5 * (bbox.ymin + bbox.ymax)")
        part_union = f"""
        UNION ALL
        SELECT
            geometry AS geom,
            CAST(ROUND({p_height}, 1) AS DOUBLE) AS h,
            CAST(ROUND(LEAST(GREATEST({p_min_h}, 0.0), GREATEST({p_height} - 1.0, 0.0)), 1) AS DOUBLE) AS b,
            {p_prox} AS near_apt,
            FALSE AS is_terminal_class
        FROM read_parquet($part_files)
        WHERE bbox.xmin <= $e AND bbox.xmax >= $w
          AND bbox.ymin <= $n AND bbox.ymax >= $s
          AND {p_height} IS NOT NULL
          AND {p_height} >= 6.0
          AND ST_IsValid(geometry)
          AND ST_GeometryType(geometry) IN ('POLYGON', 'MULTIPOLYGON')
        """

    con.execute(
        f"""
        CREATE OR REPLACE TEMP TABLE svs_raw AS
        WITH combined AS (
            SELECT
                geometry AS geom,
                CAST(ROUND({b_height}, 1) AS DOUBLE) AS h,
                CAST(ROUND(LEAST(GREATEST({b_min_h}, 0.0), GREATEST({b_height} - 1.0, 0.0)), 1) AS DOUBLE) AS b,
                {b_prox} AS near_apt,
                ({b_class} IN ('transportation', 'hangar', 'terminal')) AS is_terminal_class
            FROM read_parquet($building_files)
            WHERE bbox.xmin <= $e AND bbox.xmax >= $w
              AND bbox.ymin <= $n AND bbox.ymax >= $s
              AND NOT COALESCE({b_has_parts}, false)
              AND COALESCE({b_height}, CASE WHEN {b_class} IN ('transportation', 'hangar', 'terminal') THEN 12.0 ELSE NULL END) >= 6.0
              AND ST_IsValid(geometry)
              AND ST_GeometryType(geometry) IN ('POLYGON', 'MULTIPOLYGON')
            {part_union}
        )
        SELECT geom, COALESCE(h, 12.0) AS h, b, near_apt, is_terminal_class
        FROM combined
        WHERE COALESCE(h, 12.0) >= 6.0
        """,
        {"building_files": building_files, "part_files": part_files, "w": w, "s": s, "e": e, "n": n},
    )

    counts = con.execute(
        """
        SELECT
            COUNT(*) FILTER (WHERE h >= 30.0) AS skyline_cnt,
            COUNT(*) FILTER (WHERE h < 30.0 AND (h >= 15.0 OR near_apt OR is_terminal_class)) AS midrise_cnt,
            MAX(h) AS max_h
        FROM svs_raw
        """
    ).fetchone()
    print(f"Extracted tiered buildings: skyline={counts[0]}, midrise={counts[1]}, max_h={counts[2]}m", flush=True)

    ogr2ogr = shutil.which("ogr2ogr") or "/opt/homebrew/bin/ogr2ogr"
    ogrinfo = shutil.which("ogrinfo") or "/opt/homebrew/bin/ogrinfo"

    with tempfile.TemporaryDirectory(prefix="svs_bld_") as tmp_dir:
        sky_fgb = os.path.join(tmp_dir, "skyline.fgb")
        mid_fgb = os.path.join(tmp_dir, "midrise.fgb")
        staging_gpkg = os.path.join(tmp_dir, "staging.gpkg")
        tmp_pmtiles = f"{out_pmtiles}.tmp"
        os.makedirs(os.path.dirname(os.path.abspath(out_pmtiles)), exist_ok=True)
        if os.path.exists(tmp_pmtiles):
            os.remove(tmp_pmtiles)

        con.execute(
            f"""
            COPY (
                SELECT geom, h, b
                FROM svs_raw
                WHERE h >= 30.0
            ) TO '{sky_fgb}' WITH (FORMAT GDAL, DRIVER 'FlatGeobuf', SRS 'EPSG:4326')
            """
        )
        con.execute(
            f"""
            COPY (
                SELECT geom, h, b
                FROM svs_raw
                WHERE h < 30.0 AND (h >= 15.0 OR near_apt OR is_terminal_class)
            ) TO '{mid_fgb}' WITH (FORMAT GDAL, DRIVER 'FlatGeobuf', SRS 'EPSG:4326')
            """
        )

        subprocess.run(
            [ogr2ogr, "-f", "GPKG", staging_gpkg, sky_fgb, "-nln", "skyline", "-nlt", "PROMOTE_TO_MULTI"],
            check=True,
        )
        subprocess.run(
            [ogr2ogr, "-f", "GPKG", "-update", "-append", staging_gpkg, mid_fgb, "-nln", "midrise", "-nlt", "PROMOTE_TO_MULTI"],
            check=True,
        )

        conf = json.dumps({
            "skyline": {"minzoom": 10, "maxzoom": 13},
            "midrise": {"minzoom": 12, "maxzoom": 13},
        })
        subprocess.run(
            [
                ogr2ogr,
                "-f", "PMTiles",
                tmp_pmtiles,
                staging_gpkg,
                "-dsco", "NAME=Sokoly SVS Tiered Buildings (NJ/NYC)",
                "-dsco", "DESCRIPTION=Tiered 3D extruded buildings (Skyline >=30m z10-13, Midrise/Airports z12-13) from Overture Maps",
                "-dsco", "MINZOOM=10",
                "-dsco", "MAXZOOM=13",
                "-dsco", f"CONF={conf}",
                "-dsco", "SIMPLIFICATION=2.0",
                "-dsco", "SIMPLIFICATION_MAX_ZOOM=1.0",
                "-dsco", "BUFFER=64",
                "-dsco", "MAX_SIZE=750000",
                "-dsco", "MAX_FEATURES=200000",
            ],
            check=True,
        )
        os.replace(tmp_pmtiles, out_pmtiles)

    size_mb = os.path.getsize(out_pmtiles) / 1_048_576.0
    print(f"Wrote {out_pmtiles} ({size_mb:.2f} MB)", flush=True)
    subprocess.run([ogrinfo, "-so", out_pmtiles], check=True)

    if clean_cache and os.path.isdir(cache_dir):
        shutil.rmtree(cache_dir, ignore_errors=True)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("out_pmtiles", help="Destination PMTiles path")
    parser.add_argument(
        "--bbox",
        default=",".join(str(v) for v in DEFAULT_BBOX),
        help="min_lon,min_lat,max_lon,max_lat (default NJ/NYC corridor)",
    )
    parser.add_argument("--release", default=DEFAULT_RELEASE, help="Overture release slug")
    parser.add_argument("--cache-dir", default=DEFAULT_CACHE_DIR, help="Local GeoParquet cache dir")
    parser.add_argument("--clean-cache", action="store_true", help="Remove downloaded GeoParquet cache after build")
    return parser.parse_args()


def main() -> int:
    ensure_duckdb()
    args = parse_args()
    parts = [float(x) for x in args.bbox.split(",")]
    if len(parts) != 4:
        raise SystemExit("Expected 4 comma-separated coordinates for --bbox")
    bbox = (parts[0], parts[1], parts[2], parts[3])
    build_pmtiles(args.out_pmtiles, bbox, args.release, args.cache_dir, args.clean_cache)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
