#!/usr/bin/env python3
"""Builds offline global `world_basemap.pmtiles` (OpenMapTiles z0..z5) + bundled Noto Sans PBFs."""

from __future__ import annotations

import concurrent.futures
import gzip
import json
import os
import struct
import sys
import urllib.request

PLANET_TILEJSON_URL = "https://tiles.openfreemap.org/planet"
FONT_BASE_URL = "https://tiles.openfreemap.org/fonts"
USER_AGENT = "Mozilla/5.0 (SokolyEFB/0.4 OfflineBasemapBuilder)"

FONT_STACKS = [
    "Noto Sans Regular",
    "Noto Sans Bold",
    "Noto Sans Italic",
]
FONT_RANGES = [
    "0-255",
    "256-511",
    "8192-8447",
    "9728-9983",
]


def zxy_to_tile_id(z: int, x: int, y: int) -> int:
    if z == 0:
        return 0
    acc = sum(1 << (2 * tz) for tz in range(z))
    n = 1 << z
    px, py = x, y
    d = 0
    s = n >> 1
    while s > 0:
        rx = 1 if (px & s) > 0 else 0
        ry = 1 if (py & s) > 0 else 0
        d += s * s * ((3 * rx) ^ ry)
        if ry == 0:
            if rx == 1:
                px = s - 1 - px
                py = s - 1 - py
            px, py = py, px
        s >>= 1
    return acc + d


def encode_varint(val: int) -> bytes:
    out = bytearray()
    while val >= 0x80:
        out.append((val & 0x7F) | 0x80)
        val >>= 7
    out.append(val)
    return bytes(out)


def encode_directory(entries: list[tuple[int, int, int, int]]) -> bytes:
    """Encodes sorted (tile_id, offset, length, run_length) tuples per PMTiles v3 spec."""
    n = len(entries)
    out = bytearray(encode_varint(n))
    last_id = 0
    for tid, _, _, _ in entries:
        out.extend(encode_varint(tid - last_id))
        last_id = tid
    for _, _, _, run_len in entries:
        out.extend(encode_varint(run_len))
    for _, _, length, _ in entries:
        out.extend(encode_varint(length))
    expected_next_offset = 0
    for idx, (_, offset, length, run_len) in enumerate(entries):
        if idx > 0 and offset == expected_next_offset:
            out.extend(encode_varint(0))
        else:
            out.extend(encode_varint(offset + 1))
        expected_next_offset = offset + length if run_len > 0 else offset
    return gzip.compress(bytes(out), compresslevel=9)


def fetch_url(url: str) -> bytes:
    req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    with urllib.request.urlopen(req, timeout=20) as resp:
        return resp.read()


def ensure_gzip(raw: bytes) -> bytes:
    if len(raw) >= 2 and raw[0] == 0x1F and raw[1] == 0x8B:
        return raw
    return gzip.compress(raw, compresslevel=6)


def download_basemap_pmtiles(out_path: str, max_zoom: int = 5) -> None:
    tj_bytes = fetch_url(PLANET_TILEJSON_URL)
    tj = json.loads(tj_bytes.decode("utf-8"))
    tiles_list = tj.get("tiles") or []
    if not tiles_list:
        raise RuntimeError("No tiles template found in OpenFreeMap TileJSON")
    template = str(tiles_list[0])

    coords: list[tuple[int, int, int, int]] = []
    for z in range(0, max_zoom + 1):
        side = 1 << z
        for x in range(side):
            for y in range(side):
                coords.append((zxy_to_tile_id(z, x, y), z, x, y))
    coords.sort(key=lambda item: item[0])

    def _job(item: tuple[int, int, int, int]) -> tuple[int, bytes]:
        tid, z, x, y = item
        url = template.replace("{z}", str(z)).replace("{x}", str(x)).replace("{y}", str(y))
        payload = ensure_gzip(fetch_url(url))
        return tid, payload

    results: list[tuple[int, bytes]] = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=24) as pool:
        for res in pool.map(_job, coords):
            results.append(res)

    results.sort(key=lambda r: r[0])

    entries: list[tuple[int, int, int, int]] = []
    tile_blob = bytearray()
    dedup: dict[bytes, tuple[int, int]] = {}
    for tid, payload in results:
        cached = dedup.get(payload)
        if cached is not None:
            off, ln = cached
        else:
            off = len(tile_blob)
            ln = len(payload)
            tile_blob.extend(payload)
            dedup[payload] = (off, ln)
        entries.append((tid, off, ln, 1))

    root_dir = encode_directory(entries)
    meta_doc = {
        "name": "Sokoly EFB Offline Global Basemap (OpenMapTiles z0-z5)",
        "format": "pbf",
        "minzoom": 0,
        "maxzoom": max_zoom,
        "bounds": [-180.0, -85.051129, 180.0, 85.051129],
        "vector_layers": tj.get("vector_layers", []),
        "attribution": tj.get("attribution", "OpenFreeMap / OpenMapTiles / OpenStreetMap"),
    }
    meta_gz = gzip.compress(json.dumps(meta_doc, separators=(",", ":")).encode("utf-8"), compresslevel=9)

    header_len = 127
    root_off = header_len
    root_len = len(root_dir)
    meta_off = root_off + root_len
    meta_len = len(meta_gz)
    leaf_off = meta_off + meta_len
    leaf_len = 0
    tile_off = leaf_off + leaf_len
    tile_len = len(tile_blob)

    header = bytearray(header_len)
    header[0:7] = b"PMTiles"
    header[7] = 3
    struct.pack_into("<QQQQQQQQ", header, 8, root_off, root_len, meta_off, meta_len, leaf_off, leaf_len, tile_off, tile_len)
    struct.pack_into("<QQ", header, 72, len(results), len(entries))
    struct.pack_into("<Q", header, 88, len(dedup))
    header[96] = 1  # clustered
    header[97] = 2  # internal compression = gzip
    header[98] = 2  # tile compression = gzip
    header[99] = 1  # tile type = MVT
    header[100] = 0  # min_zoom
    header[101] = max_zoom  # max_zoom
    struct.pack_into("<iiii", header, 102, -1_800_000_000, -850_511_290, 1_800_000_000, 850_511_290)
    header[118] = 2  # center_zoom
    struct.pack_into("<ii", header, 119, -960_000_000, 390_000_000)

    os.makedirs(os.path.dirname(os.path.abspath(out_path)), exist_ok=True)
    tmp_path = f"{out_path}.tmp"
    with open(tmp_path, "wb") as f:
        f.write(header)
        f.write(root_dir)
        f.write(meta_gz)
        f.write(tile_blob)
    os.replace(tmp_path, out_path)
    print(f"Wrote {len(results)} tiles ({len(dedup)} unique blobs, {os.path.getsize(out_path) / 1_048_576.0:.2f} MB) -> {out_path}")


def download_fonts(fonts_dir: str) -> None:
    count = 0
    for stack in FONT_STACKS:
        stack_dir = os.path.join(fonts_dir, stack)
        os.makedirs(stack_dir, exist_ok=True)
        for rng in FONT_RANGES:
            dest = os.path.join(stack_dir, f"{rng}.pbf")
            enc_stack = stack.replace(" ", "%20")
            data = fetch_url(f"{FONT_BASE_URL}/{enc_stack}/{rng}.pbf")
            if len(data) < 64:
                raise RuntimeError(f"Font PBF unexpectedly small for {stack}/{rng}: {len(data)} bytes")
            tmp = f"{dest}.tmp"
            with open(tmp, "wb") as f:
                f.write(data)
            os.replace(tmp, dest)
            count += 1
    print(f"Wrote {count} bundled Noto Sans glyph PBF files -> {fonts_dir}")


def main() -> int:
    if len(sys.argv) != 3:
        print(f"usage: {sys.argv[0]} <world_basemap.pmtiles> <fonts_dir>", file=sys.stderr)
        return 2
    download_basemap_pmtiles(sys.argv[1], max_zoom=5)
    download_fonts(sys.argv[2])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
