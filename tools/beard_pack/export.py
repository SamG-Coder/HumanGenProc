"""Extract three original dormant guide banks without loading any Blender scripts."""
import csv
import hashlib
from pathlib import Path
import struct

ROOT = Path(__file__).resolve().parents[2]
SOURCE = "f4805f82cc5e26cb127aa68431c03f6284e29fc57d3bf0307e993177463e681d"
REGIONS = ["Cheeks", "Jaw and chin", "Upper lip"]


def extract(source, rows):
    if hashlib.sha256(source).hexdigest() != SOURCE:
        raise ValueError("Unrecognized Blender groom sample")
    offset, banks = 0, {}
    for row in rows:
        n, points = struct.unpack_from("<II", source, offset)
        name = row["region"]
        if (n, points) != (int(row["pool"]), int(row["points"])):
            raise ValueError(f"Pool mismatch for {name}")
        end = offset + 8 + n * (32 + points * 16)
        if name in REGIONS:
            if int(row["active"]) or points != 7 or name in banks:
                raise ValueError(f"Unexpected dormant bank {name}")
            banks[name] = source[offset:end]
        offset = end
    if offset != len(source) or list(banks) != REGIONS:
        raise ValueError("Incomplete groom registry")
    return b"".join(banks.values())


if __name__ == "__main__":
    data = (ROOT / ".local/groom/pass1/guides.bin").read_bytes()
    with (ROOT / "research/hair.csv").open(encoding="utf8", newline="") as f:
        blob = extract(data, csv.DictReader(f))
    dest = ROOT / ".local/beard/guides.bin"
    dest.parent.mkdir(exist_ok=True)
    if dest.exists():
        if dest.read_bytes() != blob:
            raise ValueError("Refusing to overwrite a different guide pack")
    else:
        with dest.open("xb") as f:
            f.write(blob)
    print(len(blob), hashlib.sha256(blob).hexdigest())
