"""Verify every catalog sprite against a local, unmodified 1.0.2.1 data.rpf.

Only reads the UI table. No decompressed game content is written to disk.
"""
import argparse
from collections import Counter
import csv
import hashlib
from pathlib import Path
import re
import struct
import zlib

ROOT = Path(__file__).resolve().parents[1]
TABLE_SHA256 = "bd33cbdf9d22c08c6c7137ca510b93327b56e6093f97b43dd2f74855cd7afb5e"


def joaat(name):
    value = 0
    for byte in name.lower().encode("ascii"):
        value = (value + byte) * 1025 & 0xFFFFFFFF
        value ^= value >> 6
    value = value * 9 & 0xFFFFFFFF
    return (value ^ (value >> 11)) * 32769 & 0xFFFFFFFF


def read_table(path):
    # Offset located with OpenRage rpf list / scan-body on the Xbox 1.0.2.1
    # archive. Reject other versions instead of guessing at their layout.
    with path.open("rb") as archive:
        archive.seek(0x1C2B9000)
        raw = archive.read(152390)
    result = bytearray()
    for _ in range(8):
        chunk = zlib.decompressobj()
        result.extend(chunk.decompress(raw, 65537))
        if not chunk.eof:
            raise ValueError("Unexpected UI data chunk")
        raw = chunk.unused_data.lstrip(b"\0")
    if hashlib.sha256(result).hexdigest() != TABLE_SHA256:
        raise ValueError("This audit only supports the 1.0.2.1 UI table")
    return result


def keys(table):
    tag, size = struct.unpack_from(">4sI", table)
    if tag != b"PSIN" or size > len(table):
        raise ValueError("Invalid metadata header")
    descriptors = []
    pos = 8
    while table[pos + 8:pos + 16] == b"\xaa" * 8:
        descriptors.append(struct.unpack_from("<II", table, pos))
        pos += 16
    pos = (pos + 15) & ~15
    tables = {}
    for kind, length in descriptors:
        if kind in (0x100, 0x102):
            stride = 16 if kind == 0x100 else 40
            assert length % stride == 0 and pos + length <= size
            ids = [struct.unpack_from("<I", table, p)[0]
                   for p in range(pos, pos + length, stride)]
            assert ids == sorted(set(ids))
            tables[kind] = set(ids)
        pos += (length + 15) & ~15
    return tables[0x100], tables[0x102]


def audit(path):
    sprites, styles = keys(read_table(path))
    assert len(sprites) == 1609 and len(styles) == 1101
    assert joaat("blip_style_store") in styles
    rows = (ROOT / "data/locations.tsv").read_text(encoding="utf-8").splitlines()
    used = Counter(line.split("\t")[5] for line in rows)
    # Include the icons assigned to additional local Menyoo atlas locations.
    source = (ROOT / "src/catalog.rs").read_text(encoding="utf-8").split("#[cfg(test)]")[0]
    for name in re.findall(r'"(blip_[a-z0-9_]+)"', source):
        if not name.endswith("_"):
            used.setdefault(name, 0)
    with (ROOT / "data/styles.tsv").open(encoding="utf-8") as file:
        mapping = list(csv.DictReader(file, delimiter="\t"))
    assert set(used) == {row["catalog"] for row in mapping}
    selected_styles = set()
    for row in mapping:
        used.setdefault(row["sprite"], 0)
        style = row["style"]
        selected_styles.add(joaat(style) if style.startswith("blip_") else int(style, 16))
    assert selected_styles <= styles
    assert joaat("blip_style_store") not in selected_styles
    print(f"{len(selected_styles)} hint styles verified")
    missing = [name for name in used if joaat(name) not in sprites]
    mission = [name for name in used if name.startswith("blip_mission_")]
    print(f"{len(sprites)} sprite IDs, {len(styles)} style/modifier IDs")
    print(f"{len(rows)} positions, {len(used)} distinct catalog and atlas sprites")
    if missing or mission:
        raise ValueError(f"Unknown {missing}, mission markers {mission}")
    print("All selected symbols found. No mission sprites.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path, help="Local GTA VI data.rpf")
    audit(parser.parse_args().archive)
