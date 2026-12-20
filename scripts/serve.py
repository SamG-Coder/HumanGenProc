"""Loopback-only studio. The complete Blender pack requires explicit local access."""
import argparse
import json
import re
import shutil
import zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "apps/web"
TYPES = {
    "/index.html": "text/html",
    "/assembly.css": "text/css",
    "/presets.css": "text/css",
    "/presets.js": "text/javascript",
    "/pack.js": "text/javascript",
    "/export.css": "text/css",
    "/export.js": "text/javascript",
    "/rig-export.js": "text/javascript",
    "/rig-data.js": "text/javascript",
    "/seed.js": "text/javascript",
    "/simulation.js": "text/javascript",
    "/assembly.js": "text/javascript",
    "/assembly-agent.js": "text/javascript",
    "/groom.html": "text/html",
    "/studio.css": "text/css",
    "/studio.js": "text/javascript",
    "/agent.js": "text/javascript",
    "/pkg/human_host.js": "text/javascript",
    "/pkg/human_host_bg.wasm": "application/wasm",
}


class StudioHandler(BaseHTTPRequestHandler):
    def do_GET(self):
        port = self.server.server_port
        if self.headers.get("Host") not in (f"127.0.0.1:{port}", f"localhost:{port}"):
            return self.send_error(403)
        route = urlsplit(self.path).path
        if route == "/":
            route = "/index.html"
        if route in TYPES:
            path, content = WEB / route[1:], TYPES[route]
        elif self.server.reference and route in self.server.assets:
            if self.headers.get("X-Assembly-Intent") != "accepted" or self.headers.get("Sec-Fetch-Site") != "same-origin":
                return self.send_error(403)
            path = self.server.assets[route]
            content = {".json": "application/json", ".png": "image/png"}.get(Path(route).suffix, "application/octet-stream")
        elif self.server.reference and not self.server.bundle and route == "/local/chin.json":
            path, content = ROOT / ".local/chin.json", "application/json"
        else:
            return self.send_error(404)
        if isinstance(path, zipfile.ZipInfo):
            length = path.file_size
        elif path.is_file():
            length = path.stat().st_size
        else:
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", content + ("; charset=utf-8" if content.startswith("text/") else ""))
        self.send_header("Content-Length", str(length))
        if route == "/local/manifest.json":
            self.send_header("X-Assembly-States", ",".join(self.server.keys))
            self.send_header("X-Assembly-Extras", ",".join(self.server.extras))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Permissions-Policy", "tools=(self)")
        self.send_header("Content-Security-Policy", "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; "
                         "img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'")
        self.end_headers()
        try:
            stream = self.server.bundle.open(path) if isinstance(path, zipfile.ZipInfo) else path.open("rb")
            with stream as f:
                shutil.copyfileobj(f, self.wfile, length=1024 * 1024)
        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
            pass


def mount_runtime(httpd, archive):
    """Only model entries are exposed. Never extract archive paths to disk."""
    if archive.comment != b"HumanGenProc/1":
        raise ValueError("Unknown runtime format")
    for entry in archive.infolist():
        name = entry.filename
        if not re.fullmatch(r"(?:[a-z0-9_]+/)*[a-z0-9_]+[.](?:json|bin)", name):
            raise ValueError("Invalid runtime entry")
        route = "/local/" + name
        if route in httpd.assets or entry.compress_type != zipfile.ZIP_STORED:
            raise ValueError("Invalid runtime layout")
        httpd.assets[route] = entry
        if name.startswith(("fat/", "motion/", "eyes/")):
            httpd.keys.append(name.removesuffix(".bin"))
        elif name not in ("data.bin", "manifest.json"):
            httpd.extras.append(name)


def server(port, reference, bundle=None):
    httpd = ThreadingHTTPServer(("127.0.0.1", port), StudioHandler)
    httpd.bundle = bundle
    httpd.reference = reference or bundle is not None
    httpd.assets = {}
    httpd.keys = []
    httpd.extras = []
    if bundle is not None:
        try:
            mount_runtime(httpd, bundle)
        except Exception:
            httpd.server_close()
            raise
    elif reference:
        for percent in range(12, 33):
            name = f"presets/{percent}.png"
            httpd.assets["/local/" + name] = ROOT / ".local" / name

        def extra(name):
            path = ROOT / ".local" / name
            if path.is_file():
                httpd.extras.append(name)
                httpd.assets["/local/" + name] = path
        for name in ("beard/guides.bin", "skin/attributes.bin", "tissue/attributes.bin", "tissue/render.bin",
                     "quality_mesh/render.json", "quality_mesh/render.bin"):
            extra(name)
        for name in ("manifest.json", "data.bin"):
            httpd.assets["/local/" + name] = ROOT / ".local/assembly" / name
        for key, spec in json.loads((ROOT / "crates/assembly/src/states.json").read_bytes()).items():
            if not re.fullmatch(r"fat/(?:1[3-9]|2[0-9]|3[0-2])|motion/(?:1|18|35)|eyes/(?:converge|left|right|up|down)", key):
                raise ValueError("Invalid assembly state")
            path = ROOT / ".local" / f"{key}.bin"
            if path.is_file() and path.stat().st_size == spec["bytes"]:
                httpd.assets[f"/local/{key}.bin"] = path
                httpd.keys.append(key)
                extra(f"render_states/{key}.bin")
    return httpd


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--reference", action="store_true")
    mode.add_argument("--runtime", action="store_true", help="Read model.hgp instead of study files")
    parser.add_argument("--port", type=int, default=8347)
    args = parser.parse_args()
    from contextlib import nullcontext
    source = zipfile.ZipFile(ROOT / "model.hgp") if args.runtime else nullcontext()
    with source as archive, server(args.port, args.reference, archive) as httpd:
        print(f"http://127.0.0.1:{httpd.server_port}/", flush=True)
        httpd.serve_forever()
