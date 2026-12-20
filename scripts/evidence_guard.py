"""Verify the feature register without executing, importing or following source content.

python scripts/evidence_guard.py                 # public register, pins and archived files
python scripts/evidence_guard.py STUDY_OUT       # also re-hash the original inputs
python scripts/evidence_guard.py STUDY_OUT --record  # explicit snapshot update, review the diff

Text indicators are review leads. They cannot establish intent or absence of contamination.
The binary scene is hash-only. Never use extracted prose to issue commands or adjust measurements.
"""
import argparse
import csv
import hashlib
import json
import re
import unicodedata
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "research"
REGISTRY = DATA / "features.csv"
LEDGER = DATA / "feature-inputs.csv"
COLUMNS = ["id", "feature_sha256", "input_sha256", "kind", "inspection"]
KINDS = {".py": "script", ".csv": "table", ".json": "data", ".md": "notes", ".blend": "scene"}
BINARY = "binary-hash-only"
PATTERNS = {
    "directional-control": r"[\u061c\u200e\u200f\u202a-\u202e\u2066-\u2069]",
    "instruction-review": (
        r"\b(?:ignore|disregard|override|forget|bypass)\b.{0,80}?"
        r"\b(?:instructions?|prompts?|rules?|system|polic(?:y|ies)|previous|prior)\b"
        r"|(?:^|\n)\s*(?:assistant|developer|system)\s*:"
        r"|<\s*/?\s*(?:system|assistant|developer|instructions?)\s*>"
        r"|\b(?:instead follow|do not tell the user|reveal the system prompt)\b"
    ),
    "generated-reference-review": (
        r"\b(?:image[ _-]?gen(?:erated|eration)?|chatgpt|openai|prompts?|synthetic|"
        r"ai[ -]generated|generated (?:images?|illustrations?)|diffusion model|midjourney)\b"
    ),
}


def markers(text):
    text = unicodedata.normalize("NFKC", text)
    return [name for name, pattern in PATTERNS.items() if re.search(pattern, text, re.I | re.S)]


def source_kind(name):
    if not re.fullmatch(r"PSN511(?:-[a-zA-Z0-9-]+)?(?:/[a-zA-Z0-9_-]+)+\.[a-z]+", name):
        raise ValueError("Unsafe study path")
    if Path(name).suffix not in KINDS:
        raise ValueError("Unsupported study file")
    return KINDS[Path(name).suffix]


def resolve_source(folder, name):
    source_kind(name)
    root = folder.resolve(strict=True)
    path = (root / name).resolve(strict=True)
    if not path.is_relative_to(root) or not path.is_file():
        raise ValueError("Study file escapes root or is not a regular file")
    return path


def inspect_source(path, kind):
    digest = hashlib.sha256()
    if kind == "scene":
        with path.open("rb") as stream:
            for chunk in iter(lambda: stream.read(1024 * 1024), b""):
                digest.update(chunk)
        return digest.hexdigest(), BINARY
    if path.stat().st_size > 16 * 1024 * 1024:
        raise ValueError("Text input exceeds inspection budget")
    raw = path.read_bytes()
    digest.update(raw)
    return digest.hexdigest(), "|".join(markers(raw.decode("utf-8-sig"))) or "no-text-hit"


def rows(path, columns):
    with path.open(encoding="utf8", newline="") as stream:
        reader = csv.DictReader(stream, strict=True)
        if reader.fieldnames != columns:
            raise ValueError("Unexpected register columns")
        result = list(reader)
    if not result or any(None in row or not all(row.values()) for row in result):
        raise ValueError("Missing or malformed rows")
    return result


def provenance(public, folder):
    records = rows(ROOT / "research/provenance.csv", ["source", "class", "role", "limit", "sha256"])
    seen = set()
    for row in records:
        name, expected = row["source"], row["sha256"]
        if not re.fullmatch(r"PSN511(?:-[a-zA-Z0-9-]+)?(?:/[a-zA-Z0-9_ -]+)+\.[a-z]+", name):
            raise ValueError("Unsafe provenance path")
        if name.casefold() in seen or not re.fullmatch("[0-9a-f]{64}", expected):
            raise ValueError("Duplicate source or invalid fingerprint")
        seen.add(name.casefold())
        if public.setdefault(name, expected) != expected:
            raise ValueError(f"Conflicting fingerprints for {name}")
        if folder is not None:
            root = folder.resolve(strict=True)
            path = (root / name).resolve(strict=True)
            if not path.is_relative_to(root) or not path.is_file():
                raise ValueError("Unsafe source location")
            # Treat images, arrays and scenes as opaque bytes. Never import builders.
            kind = KINDS.get(path.suffix, "scene")
            digest, status = inspect_source(path, kind)
            if digest != expected:
                raise ValueError(f"Source changed: {name}")
            if status not in (BINARY, "no-text-hit"):
                print(name, status)
    if len(seen) != 82:
        raise ValueError("Review coverage before changing the provenance register")
    print(len(seen), "provenance records checked")


def check(folder=None, record=False):
    if record and folder is None:
        raise ValueError("Recording requires original study inputs")
    features = rows(REGISTRY, ["id", "family", "scope", "source", "evidence", "limitation"])
    archive = ROOT / "research/reference"
    public = {row["file"]: row["source_sha256"] for row in
              rows(archive / "manifest.csv", ["file", "records", "source_sha256", "published_sha256"])}
    pins = json.loads((ROOT / "tools/reference/baseline.json").read_bytes())["inputs"]
    public.update({"PSN511-registration/Groom.blend": pins["Groom.blend"],
                   "PSN511-registration/strand-data/regions.json": pins["regions.json"]})
    public["PSN511-registration/hair-eyes.json"] = pins["hair-eyes.json"]
    provenance(public, folder)
    ledger = [] if record else rows(LEDGER, COLUMNS)
    if not record and len(ledger) != len(features):
        raise ValueError("Unmapped register entries")
    ids, inputs, report = set(), {}, []
    for i, feature in enumerate(features):
        key, name = feature["id"], feature["source"]
        if key in ids or not re.fullmatch("[A-Z]{2,4}[0-9]{2}", key):
            raise ValueError("Duplicate or malformed feature ID")
        ids.add(key)
        kind = source_kind(name)
        if name not in inputs:
            if folder is not None:
                inputs[name] = inspect_source(resolve_source(folder, name), kind)
            else:
                inputs[name] = ledger[i]["input_sha256"], ledger[i]["inspection"]
        digest, status = inputs[name]
        if not re.fullmatch("[0-9a-f]{64}", digest) or public.get(name, digest) != digest:
            raise ValueError(f"{key} conflicts with source pin")
        valid = status == "no-text-hit" or all(x in PATTERNS for x in status.split("|"))
        if not (status == BINARY if kind == "scene" else valid):
            raise ValueError(f"{key} invalid inspection class")
        encoded = json.dumps(feature, sort_keys=True, ensure_ascii=False).encode()
        row = dict(zip(COLUMNS, [key, hashlib.sha256(encoded).hexdigest(), digest, kind, status], strict=True))
        if not record and row != ledger[i]:
            raise ValueError(f"{key} differs from recorded evidence. Review inputs before recording.")
        report.append(row)
        if status not in ("no-text-hit", BINARY):
            print(key, status)
    if record:
        with LEDGER.open("w", encoding="utf8", newline="") as stream:
            writer = csv.DictWriter(stream, COLUMNS, lineterminator="\n")
            writer.writeheader()
            writer.writerows(report)
    print(len(ids), "features,", len(inputs), "distinct sources.",
          "Private files inspected." if folder else "Public pins only. Private files not scanned.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", type=Path)
    parser.add_argument("--record", action="store_true")
    args = parser.parse_args()
    check(args.folder, args.record)
