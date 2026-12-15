"""Verify the world-region discovery IDs directly against GTA VI 1.0.2.1."""
import argparse
import csv
from pathlib import Path
import struct
import zlib

# Only the two known region components. Ignore secondary references to a
# trigger. Multiple shapes can discover the same shop or vehicle jump.
LAYOUT = {0xB29545A0: (96, 12), 0x93FEA1F4: (288, 48)}


def metadata(area, start):
    block = bytearray()
    for _ in range(64):
        decoder = zlib.decompressobj()
        src = area[start:start + 66560]
        chunk = decoder.decompress(src, 65537)
        if not decoder.eof or len(chunk) > 65536:
            return
        block.extend(chunk)
        if block[:4] != b"PSIN":
            return
        size = int.from_bytes(block[4:8], "big")
        if len(block) >= size:
            return block[:size]
        if len(chunk) < 65536:
            return
        start = (start + len(src) - len(decoder.unused_data) + 15) & ~15


def discovery_ids(levels):
    # This is the location region in the checked build, not a scan of all
    # scripts or of all the assets loaded in a particular story chapter.
    with levels.open("rb") as stream:
        stream.seek(0xF8000000)
        area = stream.read(0x2000000)
    for start in range(0, len(area), 4096):
        if area[start] != 0x78:
            continue
        try:
            block = metadata(area, start)
        except zlib.error:
            continue
        if not block:
            continue
        pos = 8
        descriptors = []
        while block[pos + 8:pos + 16] == b"\xaa" * 8:
            descriptors.append(struct.unpack_from("<II", block, pos))
            pos += 16
        pos = (pos + 15) & ~15
        for kind, length in descriptors:
            if kind in LAYOUT:
                stride, offset = LAYOUT[kind]
                assert length % stride == 0 and pos + length <= len(block)
                for address in range(pos, pos + length, stride):
                    key = struct.unpack_from("<I", block, address + offset)[0]
                    if key:
                        yield key
            pos += (length + 15) & ~15


def audit(levels):
    with (Path(__file__).resolve().parents[1] / "data/native.tsv").open(encoding="utf-8") as file:
        expected = {int(row["key"], 16) for row in csv.DictReader(file, delimiter="\t")
                    if row["source"] == "region"}
    actual = set(discovery_ids(levels))
    assert 0x69FDDB54 in actual
    assert actual == expected, (len(actual), len(expected), sorted(actual ^ expected)[:10])
    print(f"All {len(actual)} nonzero discovery IDs in both region components matched.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("levels", type=Path)
    audit(parser.parse_args().levels)
