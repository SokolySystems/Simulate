#!/usr/bin/env python3
"""Keep the bundled NASR archive and manifest together, including vertical references."""

import datetime
import gzip
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

# Build-time Flightbag CLI. The runtime decodes the tile attributes directly.
COMPILER_REV = "524a305831661daddede15104becaa15f2f7fcef"
FIELDS = {"source_lower_datum", "source_upper_datum", "sector_upper_datum",
          "sector_upper_ft", "lower_exclusive", "upper_exclusive", "sector_upper_descriptor",
          "lower_min_agl_ft", "upper_min_agl_ft", "notes"}


def verify(file, record):
    digest = hashlib.sha256()
    with file.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    if file.stat().st_size != record["size_bytes"] or digest.hexdigest() != record["sha256_hex"]:
        raise ValueError(f"{file} does not match the NASR manifest")


def preserves_datums(file):
    with file.open("rb") as stream:
        header = stream.read(127)
        if header[:8] != b"PMTiles\x03":
            raise ValueError(f"invalid PMTiles header in {file}")
        offset, length = struct.unpack_from("<QQ", header, 24)
        stream.seek(offset)
        raw = stream.read(length)
        metadata = json.loads(gzip.decompress(raw) if header[97] == 2 else raw)
    return any(layer["id"] == "airspace" and FIELDS.issubset(layer["fields"])
               for layer in metadata["vector_layers"])


def nasr_source(work, manifest):
    cycle = datetime.date.fromisoformat(manifest["effective_date"]).isoformat()
    filename = f"28DaySubscription_Effective_{cycle}.zip"
    url = f"https://nfdc.faa.gov/webContent/28DaySub/{filename}"
    upstream = manifest["upstream_nasr"]
    if (upstream["authority"], upstream["url"], upstream["filename"]) != ("faa_nasr", url, filename):
        raise ValueError(f"unexpected upstream NASR source for {cycle}")
    sibling = Path(__file__).resolve().parents[3] / "Flightbag" / "data" / "cache" / cycle / filename
    archive = Path(os.environ.get("FLIGHTBAG_NASR_ZIP", sibling))
    if not archive.exists() and "FLIGHTBAG_NASR_ZIP" not in os.environ:
        archive = work / filename
        subprocess.run(["curl", "--fail", "--location", "--proto", "=https", "--retry", "3",
                        "--output", archive, url], check=True)
    verify(archive, upstream)
    return archive


def stage(directory, source=None):
    airspace = directory / "airspace.pmtiles"
    manifest_path = directory / "flightbag_nasr_manifest.json"
    candidate = source / airspace.name if source else airspace
    metadata = source / "manifest.json" if source else manifest_path
    manifest = json.loads(metadata.read_bytes())
    verify(candidate, manifest["airspace_pmtiles"])
    if preserves_datums(candidate):
        if source:
            with tempfile.TemporaryDirectory(dir=directory) as tmp:
                tile = Path(tmp) / airspace.name
                desc = Path(tmp) / manifest_path.name
                shutil.copyfile(candidate, tile)
                desc.write_bytes(metadata.read_bytes())
                verify(tile, json.loads(desc.read_bytes())["airspace_pmtiles"])
                tile.replace(airspace)
                desc.replace(manifest_path)
        return

    # Rendering datums collapse FL into MSL and UNL into finite feet. Only the
    # exact NASR subscription that produced this edition can recover them.
    with tempfile.TemporaryDirectory(dir=directory) as tmp:
        work = Path(tmp)
        archive = nasr_source(work, manifest)
        output = work / "compiled"
        subprocess.run(["cargo", "install", "--locked", "--root", work, "--git",
                        "https://github.com/SokolySystems/Flightbag", "--rev", COMPILER_REV,
                        "--bin", "flightbag", "flightbag-cli"], check=True)
        subprocess.run([work / "bin/flightbag", "build-nasr", "--cycle", manifest["effective_date"],
                        "--zip-path", archive, "--out-dir", output], check=True)
        updated = json.loads((output / "manifest.json").read_bytes())
        for key in ("edition_id", "airac_code", "effective_from_utc", "effective_until_utc", "upstream_nasr"):
            if updated[key] != manifest[key]:
                raise ValueError(f"NASR edition changed during compilation ({key})")
        tile = output / "airspace.pmtiles"
        verify(tile, updated["airspace_pmtiles"])
        if not preserves_datums(tile):
            raise ValueError("missing NASR vertical references in compiled archive")
        tile.replace(airspace)
        (output / "manifest.json").replace(manifest_path)
        print(f"built  {airspace.name} from verified NASR {updated['effective_date']}")


def stage_web():
    # The URL is content-addressed to prevent browser range caches mixing editions.
    source = Path(__file__).resolve().parents[2] / "target/ipad-bundle-resources"
    airspace = source / "airspace.pmtiles"
    metadata = source / "flightbag_nasr_manifest.json"
    if not airspace.is_file() or not metadata.is_file():
        return
    if not preserves_datums(airspace):
        raise ValueError("Missing NASR references. Run flightdeck/scripts/fetch-bundle-resources.sh to restage the iPad archive.")
    record = json.loads(metadata.read_bytes())["airspace_pmtiles"]
    verify(airspace, record)
    name = f"airspace-{record['sha256_hex']}.pmtiles"
    shutil.copyfile(airspace, Path(os.environ["TRUNK_STAGING_DIR"]) / name)


if __name__ == "__main__":
    if sys.argv[1:] == ["--web"]:
        stage_web()
    else:
        stage(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None)
