"""Write the static alpha's credits and resolved runtime notices to a new file.

Run with the same locked checkout, Rust toolchain and registry as the public
host. Install that toolchain's rust-docs component for its library notices.
"""
import argparse
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
TARGET = "wasm32-unknown-unknown"
FEATURE = "public-alpha"


def command(*args):
    return subprocess.check_output(args, cwd=ROOT, text=True, encoding="utf8").strip()


def read(path):
    text = path.read_text(encoding="utf-8-sig").strip()
    if not text or "\0" in text:
        raise ValueError(f"Invalid notice in {path.name}")
    return text


def runtime_crates():
    # Cargo resolves features, aliases and target-only dependencies. The
    # optional audit binary is absent from this feature set. Skip host tools,
    # build scripts, procedural macros and development-only dependencies.
    tree = command("cargo", "tree", "--locked", "-p", "human-host", "--target", TARGET,
                   "--no-default-features", "--features", FEATURE, "--edges", "normal,no-proc-macro",
                   "--prefix", "none", "--format", "{p}", "--no-dedupe")
    metadata = json.loads(command("cargo", "metadata", "--locked", "--format-version", "1",
                                  "--filter-platform", TARGET, "--no-default-features",
                                  "--features", "human-host/" + FEATURE))
    resolved = {(p["name"], "v" + p["version"]): p for p in metadata["packages"]}
    keys = {tuple(row.split()[:2]) for row in tree.splitlines()}
    if not keys or not any(name == "human-host" for name, _ in keys):
        raise ValueError("Missing Studio package in the runtime tree")
    for key in sorted(keys):
        package = resolved[key]
        if package["id"] in metadata["workspace_members"]:
            continue
        if package["source"] != "registry+https://github.com/rust-lang/crates.io-index":
            raise ValueError(f"Review non-registry dependency {key}")
        yield package


def crate_notice(package):
    name, version, license_id = (package[k] for k in ("name", "version", "license"))
    root = Path(package["manifest_path"]).parent
    lines = [f"{name} {version}", f"https://crates.io/crates/{name}/{version}"]
    # Select MIT where offered, with the required Unicode data notice.
    if (name, version, license_id) == ("profiling", "1.0.18", "MIT OR Apache-2.0"):
        # The published crate omits the two licence files linked by its README.
        lines += ["Philip Degarmo, profiling", "Apache-2.0 (full text below)"]
    elif license_id == "Zlib":
        lines.append(read(root / "LICENSE"))
    elif license_id in {"MIT", "MIT OR Apache-2.0", "Apache-2.0 OR MIT", "Apache-2.0/MIT",
                        "MIT OR Apache-2.0 OR Zlib", "MIT OR Zlib OR Apache-2.0",
                        "Zlib OR Apache-2.0 OR MIT", "Unlicense OR MIT", "0BSD OR MIT OR Apache-2.0",
                        "(MIT OR Apache-2.0) AND Unicode-3.0"}:
        filenames = ["LICENSE-MIT", "LICENSE.MIT", "LICENSE-MIT.md"]
        if license_id == "MIT":
            filenames += ["LICENSE", "LICENSE.txt"]
        path = next((root / f for f in filenames if (root / f).is_file()), None)
        if path is None:
            raise ValueError(f"Missing MIT text for {name} {version}")
        lines.append(read(path))
        if "AND Unicode-3.0" in license_id:
            lines.append(read(root / "LICENSE-UNICODE"))
    else:
        raise ValueError(f"Review licence for {name} {version}: {license_id}")
    for file in ("NOTICE", "NOTICE.txt", "NOTICE.md"):
        if (root / file).is_file():
            lines.append(read(root / file))
    return "\n".join(lines)


class LibraryText(HTMLParser):
    """Preserve the installed Rust library's notices, including preformatted text."""

    def __init__(self):
        super().__init__()
        self.parts = []

    def handle_data(self, data):
        self.parts.append(data)

    def handle_endtag(self, tag):
        if tag in ("p", "li", "div", "summary", "h1", "h2", "pre"):
            self.parts.append("\n")


def library_notices():
    doc = Path(command("rustc", "--print", "sysroot")) / "share/doc/rust"
    source = doc / "COPYRIGHT-library.html"
    if not source.is_file():
        raise ValueError("Install matching notices with rustup component add rust-docs")
    parser = LibraryText()
    parser.feed(read(source))
    parser.close()
    text = re.sub(r"\n[ \t\n]*\n", "\n\n", "".join(parser.parts)).strip()
    if "Rust Standard Library" not in text or "Copyright" not in text:
        raise ValueError("Unexpected Rust library notice format")
    yield "Rust standard library notices (all platforms)\n" + text
    for license_id in ("Apache-2.0", "MIT", "BSD-2-Clause", "Unicode-3.0", "CC-BY-SA-4.0"):
        yield read(doc / "licenses" / (license_id + ".txt"))


def collect():
    document = read(ROOT / "docs/alpha-provenance.md")
    credit, = re.findall(r"^~~~text\n(.+?)\n~~~$", document, re.M | re.S)
    if not all(term in credit for term in ("BodyParts3D", "Z-Anatomy", "CC BY-SA 4.0", "Cessford")):
        raise ValueError("Missing anatomical source credits")
    runtime = [crate_notice(package) for package in runtime_crates()]
    parts = ["HumanGenProc browser alpha\nModel, software and third-party notices", credit,
             "Original HumanGenProc software\n" + read(ROOT / "LICENSE"),
             read(ROOT / "THIRD_PARTY_NOTICES.txt"),
             f"Rust WebAssembly runtime dependencies ({len(runtime)})",
             *runtime, *library_notices()]
    return ("\n\n" + "=" * 72 + "\n\n").join(parts) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="New UTF-8 text file")
    output = parser.parse_args().output
    if output.exists() or output.is_symlink():
        parser.error("Choose a new output file")
    text = collect()
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("x", encoding="utf8", newline="\n") as stream:
        stream.write(text)


if __name__ == "__main__":
    main()
