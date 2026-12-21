"""Stage the public Studio under .local from audited static inputs only.

The local server, licensed animation, whole model archive and diagnostic
streams are never opened. Rebuild the shell from source for each release.
"""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import zlib

from alpha_licenses import collect
from build_hybrid import (BINDGEN, EYE_STREAM, FITTED, LOCAL, ROOT, WEB,
                          cargo, check_edit_streams, digest, require)
from verify_pages import (BAKE, LAYERS, PROCEDURAL, UNPUBLISHED, check_site,
                          check_glb, check_pack, check_layers)

SURFACE = "f6ba0b79369d96a0720d18ee475d5137c87f8daa1f62232a8c3df1619073179d"
MANDIBLE = "9eefb786df43010928a50fd322414060ca0a34ffbd39c66fbfea55f2d7bb5be9"
ALPHA = ROOT / WEB / "alpha"


def asset(root, name):
    path = root / name
    require(path.resolve(strict=True) == path and path.is_file(), f"Missing or linked asset {name}")
    return path


def static_pages(bake):
    """Audit both immutable manifests, including each 12-byte sharing pointer."""
    result = set()
    for level, pin in FITTED.items():
        name = level + ".json"
        meta = asset(bake, name)
        require(digest(meta) == pin, "Unexpected page inventory")
        result.add(name)
        for i, row in enumerate(json.loads(meta.read_bytes())["chunks"]):
            layers = {page["layer"] for page in row["pages"]}
            require(len(layers) == 1, "Mixed layer page")
            if layers & (UNPUBLISHED | PROCEDURAL):
                continue
            name = f"{level}-{i:03}.bin"
            if i in LAYERS[level]:
                result.add(name)
                continue
            require(level == "viewport", f"Unrecognised page {name}")
            shared = i if i <= 15 else 31 if i == 20 else i + 12
            target = f"full-{shared:03}.bin"
            require(shared in LAYERS["full"] and asset(bake, name).read_bytes() == target.encode(),
                    f"Unexpected sharing pointer {name}")
    return result


def stage_model(studio, rig, detail, assets):
    assets.mkdir()
    bake = assets / "bake"
    bake.mkdir()
    check_edit_streams(studio, combined=False)
    source = studio / "bake"
    selected = static_pages(source)
    require(digest(asset(source, "eyes.bin")) == EYE_STREAM, "Optical stream changed")
    selected.add("eyes.bin")
    selected.update(p.name for p in source.iterdir() if p.name.startswith(("adipose", "exterior")))
    require(selected | {"detail.bin"} == BAKE, "Unexpected static selection")
    for name in sorted(selected):
        shutil.copyfile(asset(source, name), bake / name)

    # The new regions were packed from registered static skin surfaces.
    # Use the Blender rest group directly, independent of the local walk.
    weights = asset(rig, "mandible.bin")
    require(digest(detail) == SURFACE and digest(weights) == MANDIBLE, "Unknown detail or jaw input")
    payload = zlib.compress(detail.read_bytes() + weights.read_bytes(), level=9)
    (bake / "detail.bin").write_bytes(payload)
    check_layers(bake)
    check_glb(asset(rig, "rig.glb"))
    check_pack(asset(rig, "rest.hgrz"))
    for name in ("rig.glb", "rest.hgrz"):
        shutil.copyfile(asset(rig, name), assets / name)
    return sha256(payload).hexdigest()


def public_html(html, detail_hash, *, portraits):
    def replace(old, new):
        nonlocal html
        require(html.count(old) == 1, f"Check public HTML marker {old[:48]}")
        html = html.replace(old, new)

    def section(start, end):
        require(html.count(start) == 1 and html.count(end) == 1, "Ambiguous editor section")
        return html[html.index(start):html.index(end, html.index(start))]

    replace('<title>HumanGenProc · Character editor</title>',
            '<title>HumanGenProc Studio · Alpha</title>\n'
            '  <meta name="description" content="Design an adult character, inspect anatomical layers '
            'and download the rest skeleton in a WebGPU browser.">')
    replace('id="viewport"', f'data-skin-detail="{detail_hash}" id="viewport"')
    if portraits:
        replace('<main id="studio"', '<main data-portraits id="studio"')
        replace('</head>', '  <link rel="preload" as="image" href="./portraits.webp">\n</head>')
    brand = section('<div class="brand">', '<button id="toggleLibrary"').strip()
    replace('<main id="loading">', f'<main id="loading">\n    {brand}')
    replace('Loading character...</div>', '''Loading character...</div>
    <p class="bootHint">The exterior loads first. Select internal layers as you need them.</p>
    <button type="button" id="retryStudio">Try again</button>
    <noscript>Enable JavaScript to run Studio.</noscript>''')
    replace('Character design</span>', 'Character design <span class="alphaTag">Alpha</span></span>')
    replace('Reference rig<small>GLB', 'Rest rig · 532 joints<small>GLB')
    replace('svg>Motion</label>', 'svg>Rig</label>')
    replace(section('            <label class="toggle">Cycle opening', '            <p id="jawStatus"'), '')
    mouth = section('<section id="mouthRig"', '          <p id="motionStatus"').rstrip()
    panel = (ALPHA / "rig.html").read_text(encoding="utf8").strip()
    require(panel.count("{mouth}") == 1, "Unexpected public rig controls")
    replace(section('        <h2>Preview motion</h2>', '      <div id="layerPanel">'),
            '        ' + panel.replace("{mouth}", mouth) + '\n      </div>\n')
    replace(section('        <button id="legOverlay"', '        <label class="toggle" id="thighControl"'), '')
    replace(section('  <dialog id="legDialog"', '</body>'), '')
    replace('id="organs">Organs', 'id="organs">Lymphatic')
    replace('id="all">Full assembly', 'id="all">All layers')
    replace('<h3>Model inventory</h3>', '<h3>Source mesh counts</h3>')
    replace('          <dt>Render subdivisions</dt><dd id="resolution"></dd>\n', '')
    replace('Study 511 &middot; Groom.blend · Reconstructed anatomy and comparative tissues. ',
            'Study 511 &middot; Reconstructed anatomy and comparative tissues. '
            'The alpha excludes vascular, neural and visceral meshes. The eyes load separately.')
    replace('<p id="materials"></p>', '''<p id="materials"></p>
        <div class="sourceLinks"><a href="./NOTICES.txt" target="_blank" rel="noopener">Credits and licences</a>
        <a href="https://github.com/SamG-Coder/HumanGenProc" target="_blank" rel="noopener">Source code</a></div>''')
    replace('<span>Rust &middot; WebGPU</span>', '''<span>Rust &middot; WebGPU</span>
      <a href="./NOTICES.txt" target="_blank" rel="noopener">Credits</a>''')
    return html


def build_host(site, detail_hash, portraits):
    version = subprocess.check_output(["wasm-bindgen", "--version"], text=True).strip()
    require(version == f"wasm-bindgen {BINDGEN}", "Mismatched wasm-bindgen")
    built = cargo("--profile", "web-procedural", "--target", "wasm32-unknown-unknown",
                  "-p", "human-host", "--lib", "--no-default-features", "--features", "public-alpha")
    wasm, features = built["human_host.wasm"]
    require(set(features) == {"public-alpha", "exterior", "generated"}, "Unexpected host features")
    pkg = site / "pkg"
    pkg.mkdir()
    subprocess.run(["wasm-bindgen", "--target", "web", "--remove-name-section", "--remove-producers-section",
                    "--no-typescript", "--out-dir", pkg, wasm], cwd=ROOT, check=True)
    require({p.name for p in pkg.iterdir()} == {"human_host.js", "human_host_bg.wasm"},
            "Unexpected browser support files")
    html = public_html((ROOT / WEB / "index.html").read_text(encoding="utf8"), detail_hash,
                       portraits=portraits is not None)
    (site / "index.html").write_bytes(html.encode())
    css = "\n".join(p.read_text(encoding="utf8") for p in (ROOT / WEB / "assembly.css", ALPHA / "alpha.css"))
    (site / "assembly.css").write_bytes(css.encode())
    (site / "assembly.js").write_bytes((ALPHA / "entry.js").read_text(encoding="utf8").encode())
    (site / "export.css").write_bytes((ROOT / WEB / "export.css").read_text(encoding="utf8").encode())
    (site / "NOTICES.txt").write_bytes(collect().encode())
    if portraits:
        shutil.copyfile(portraits, site / "portraits.webp")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    parser.add_argument("--from-studio", type=Path, required=True)
    parser.add_argument("--rig", type=Path, required=True)
    parser.add_argument("--detail", type=Path, required=True)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--portraits", type=Path)
    group.add_argument("--preview", action="store_true", help="Local bootstrap to render fresh preset portraits")
    args = parser.parse_args()
    dest = args.output.resolve()
    require(dest.is_relative_to(LOCAL.resolve()) and not args.output.is_symlink() and not dest.exists(),
            "Choose a fresh site path under .local")
    dest.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=dest.parent, prefix=".pages-") as scratch:
        site = Path(scratch) / "stage"
        site.mkdir()
        pin = stage_model(args.from_studio.resolve(strict=True), args.rig.resolve(strict=True),
                          args.detail.resolve(strict=True), site / "assets")
        build_host(site, pin, args.portraits)
        if not args.preview:
            check_site(site)
        site.rename(dest)
        print("Staged", dest)


if __name__ == "__main__":
    main()
