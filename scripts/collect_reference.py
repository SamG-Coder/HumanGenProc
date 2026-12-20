"""Extract reviewed model diagnostics from a local study. Inspect diffs before publishing."""
import csv
import hashlib
import io
import re
import sys
from collections import defaultdict
from pathlib import Path

TABLES = {
    "PSN511": "bones review-3d",
    "PSN511-motion/checks": "nodes controls patella-L patella-R",
    "PSN511-face": "sampling",
    "PSN511-registration": "contacts margins topology",
    "PSN511-skin": "distribution rest poses final_walk_12 final_walk_18 final_walk_25 final_walk_32",
    "PSN511-voxel": "pairs penetration summary new-crossings",
    "PSN511-assembly-film": "metrics privacy-audit",
}


def digest(data):
    return hashlib.sha256(data).hexdigest()


def extract(root, dest):
    dest.mkdir(parents=True, exist_ok=False)
    manifest = []
    for folder, names in TABLES.items():
        for name in names.split():
            key = f"{folder}/{name}.csv"
            raw = (root / key).read_bytes()
            data = raw.decode("utf-8-sig").replace("\r\n", "\n").encode()
            rows = list(csv.reader(io.StringIO(data.decode()), strict=True))
            if not rows or any(len(r) != len(rows[0]) for r in rows):
                raise ValueError(key)
            path = dest / key
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
            manifest.append((key, len(rows) - 1, digest(raw), digest(data)))

    links = defaultdict(set)
    for note in root.glob("PSN511*/*.md"):
        for url in re.findall(r"https://[^\s\)\]>]+", note.read_text(encoding="utf-8-sig")):
            if re.search(r"[@?]|/SAMEA|\.(xlsx|zip|jpg|docx)$", url, re.I):
                continue
            links[url.split("#")[0]].add(note.relative_to(root).as_posix())

    with (dest / "sources.csv").open("w", encoding="utf8", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(["url", "study_notes"])
        for url, notes in sorted(links.items()):
            writer.writerow([url, " | ".join(sorted(notes))])
    with (dest / "manifest.csv").open("w", encoding="utf8", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(["file", "records", "source_sha256", "published_sha256"])
        writer.writerows(manifest)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit("Usage: python scripts/collect_reference.py STUDY_OUT NEW_DIRECTORY")
    extract(Path(sys.argv[1]), Path(sys.argv[2]))
