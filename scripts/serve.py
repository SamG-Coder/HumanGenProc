"""Loopback-only studio. The complete Blender pack requires explicit local access."""
import argparse
import json
import shutil
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import urlsplit

ROOT = Path(__file__).resolve().parents[1]
WEB = ROOT / "apps/web"
TYPES = {
    "/index.html": "text/html",
    "/assembly.css": "text/css",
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
            content = "application/json" if path.suffix == ".json" else "application/octet-stream"
        elif self.server.reference and route == "/local/chin.json":
            path, content = ROOT / ".local/chin.json", "application/json"
        else:
            return self.send_error(404)
        if not path.is_file():
            return self.send_error(404)
        self.send_response(200)
        self.send_header("Content-Type", content + ("; charset=utf-8" if content.startswith("text/") else ""))
        self.send_header("Content-Length", str(path.stat().st_size))
        self.send_header("Cache-Control", "no-store")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Permissions-Policy", "tools=(self)")
        self.send_header("Content-Security-Policy", "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; "
                         "img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; object-src 'none'")
        self.end_headers()
        try:
            with path.open("rb") as f:
                shutil.copyfileobj(f, self.wfile, length=1024 * 1024)
        except (BrokenPipeError, ConnectionResetError, ConnectionAbortedError):
            pass


def server(port, reference):
    httpd = ThreadingHTTPServer(("127.0.0.1", port), StudioHandler)
    httpd.reference = reference
    httpd.assets = {}
    if reference:
        for name in ("manifest.json", "data.bin"):
            httpd.assets["/local/" + name] = ROOT / ".local/assembly" / name
        for key in json.loads((ROOT / "crates/assembly/src/states.json").read_bytes()):
            httpd.assets[f"/local/{key}.bin"] = ROOT / ".local" / f"{key}.bin"
    return httpd


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--port", type=int, default=8347)
    args = parser.parse_args()
    with server(args.port, args.reference) as httpd:
        suffix = ""
        print(f"http://127.0.0.1:{httpd.server_port}/{suffix}", flush=True)
        httpd.serve_forever()
