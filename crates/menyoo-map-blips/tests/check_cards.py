"""Read-only GTA VI 1.0.2.1 checks for map text labels. No strings are exported."""
import argparse
import csv
import hashlib
from pathlib import Path
import struct
import zlib


LANGUAGES = {
    "en": (0x19BE010, 1343296, "54785f705e58d312f0347cf289413e19ffb8f150e0791b9f4b3809d522cb6c06"),
    "de": (0x4F8F010, 1480373, "5f4bc6125469f88d22eb24bb2662fa11de5818c19802effc30dffbbf5c1e253f"),
}


def description_id(name):
    # Undo the final Jenkins mix before continuing the lowercase key.
    v = (name * 0x3FFF8001) & 0xFFFFFFFF
    v = ((v ^ (v >> 11) ^ (v >> 22)) * 0x38E38E39) & 0xFFFFFFFF
    for byte in b"_desc":
        v = (v + byte) * 1025 & 0xFFFFFFFF
        v ^= v >> 6
    v = v * 9 & 0xFFFFFFFF
    return (v ^ (v >> 11)) * 32769 & 0xFFFFFFFF


def text_labels(path, language):
    offset, length, digest = LANGUAGES[language]
    with path.open("rb") as archive:
        archive.seek(offset)
        chunk = archive.read(length)
    data = bytearray()
    for _ in range(2):
        if not chunk:
            break
        decoder = zlib.decompressobj()
        data.extend(decoder.decompress(chunk, (1 << 22) + 1))
        if not decoder.eof:
            raise ValueError(f"{language}: invalid block")
        chunk = decoder.unused_data.lstrip(b"\0")
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"{language}: expected the GTA VI 1.0.2.1 language table")

    directory = struct.unpack_from("<I", data, 0x38)[0] & 0xFFFFFF
    strings = {}
    for block in range(1, 7):
        kind, size, base = struct.unpack_from("<IIQ", data, directory + (block - 1) * 16)
        strings[block] = (base & 0xFFFFFF, size, kind)
    offsets, offset_size, kind = strings[1]
    index, index_size, index_kind = strings[3]
    assert kind == 0xA8478889 and index_kind == 0x101
    keys = set()
    for pos in range(index, index + index_size, 16):
        label, reserved, ref = struct.unpack_from("<IIQ", data, pos)
        # Ignore bucket metadata and language-specific inflection records.
        if reserved or ref & 0xFFFFFF != 1:
            continue
        slot = (ref >> 24) * 16
        assert slot < offset_size
        ptr = struct.unpack_from("<Q", data, offsets + slot + 8)[0]
        base, length, kind = strings[ptr & 0xFFFFF]
        start = base + (ptr >> 20)
        assert kind == 0x10 and start < base + length
        end = data.index(0, start, base + length)
        if end > start:
            data[start:end].decode("utf-8")
            keys.add(label)
    return keys


def audit(archive):
    root = Path(__file__).resolve().parents[1]
    with (root / "data/native.tsv").open(encoding="utf-8") as file:
        sites = list(csv.DictReader(file, delimiter="\t"))
    keys = [int(s["key"], 16) for s in sites]
    assert keys == sorted(set(keys)) and all(keys)
    rows = (root / "data/locations.tsv").read_text(encoding="utf-8").splitlines()
    indices = set()
    for site in sites:
        if site["row"] == "-":
            assert site["source"] in ("region", "poi")
            continue
        row = int(site["row"])
        assert 1 <= row <= len(rows) and row not in indices
        indices.add(row)
        category, name, *_ = rows[row - 1].split("\t")
        assert category == site["category"]
        if name in ("Eager Beaver Express", "Eager Beaver Gas"):
            assert int(site["key"], 16) == (0x69FDDB54 if name.endswith("Express") else 0x416906E5)
    labels = text_labels(archive, "de") & text_labels(archive, "en")
    names = set(keys) & labels
    bodies = {k for k in names if description_id(k) in labels}
    assert {0x69FDDB54, 0x416906E5} <= bodies
    assert description_id(0x69FDDB54) == 0x0DADBB8F
    assert description_id(0x416906E5) == 0x6555464F
    print(f"{len(keys)} candidate keys, {len(names)} direct names, "
          f"{len(bodies)} matching _desc labels in both languages")
    print("Eager Beaver Express and adjacent gas station have distinct names and descriptions.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    audit(parser.parse_args().archive)
