"""Sitio «externo» de la prueba de humo. Sirve esta carpeta en este equipo (con rangos).
Escucha en todas las direcciones: las pruebas con el núcleo de verdad no pueden usar 127.0.0.1
(el núcleo no deja abrir este mismo equipo) y entran por la dirección de la red local.

Uso: python3 servidor.py PUERTO [PUERTO…]   (cada puerto es un origen distinto: sirve para los
marcos de otro sitio). El video es el de la clase de ejemplo del proyecto.
"""
import os, re, sys, threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

ROOT = os.path.dirname(os.path.abspath(__file__))
VIDEO = os.path.normpath(os.path.join(ROOT, "..", "..", "..", "crates", "aula-core", "demo", "video-pare.webm"))
TYPES = {".css": "text/css", ".html": "text/html; charset=utf-8", ".webm": "video/webm", ".js": "text/javascript", ".png": "image/png"}
ESTRICTA = "default-src 'self'; style-src 'self'; script-src 'self' 'unsafe-inline'; media-src 'self'; require-trusted-types-for 'script'"


class H(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *a):
        pass

    def do_GET(self):
        path = self.path.split("?")[0].split("#")[0]
        if path == "/":
            path = "/larga.html"
        f = VIDEO if path == "/video.webm" else os.path.normpath(os.path.join(ROOT, path.lstrip("/")))
        if path == "/descarga.bin":
            # Un archivo que el servidor manda «para guardar».
            body = b"ARCHIVO-DE-INTERNET" * 64
            self.send_response(200)
            self.send_header("Content-Type", "application/octet-stream")
            self.send_header("Content-Disposition", 'attachment; filename="descarga.bin"')
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        if not (f == VIDEO or f.startswith(ROOT + os.sep)) or not os.path.isfile(f):
            body = b"no existe"
            self.send_response(404)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            self.wfile.write(body)
            return
        data = open(f, "rb").read()
        total, status, extra = len(data), 200, []
        m = re.match(r"bytes=(\d*)-(\d*)", self.headers.get("Range", ""))
        if m:
            a = int(m.group(1) or 0)
            b = min(int(m.group(2) or total - 1), total - 1)
            data, status = data[a:b + 1], 206
            extra.append(("Content-Range", f"bytes {a}-{b}/{total}"))
        self.send_response(status)
        self.send_header("Content-Type", TYPES.get(os.path.splitext(f)[1], "application/octet-stream"))
        self.send_header("Accept-Ranges", "bytes")
        self.send_header("Content-Length", str(len(data)))
        self.send_header("Cache-Control", "no-store")
        if path == "/larga.html":
            self.send_header("X-Frame-Options", "DENY")  # no se dejaría incrustar: aquí es la página principal
        if path == "/estricta.html":
            self.send_header("Content-Security-Policy", ESTRICTA)
        for k, v in extra:
            self.send_header(k, v)
        self.end_headers()
        try:
            self.wfile.write(data)
        except Exception:
            pass


if __name__ == "__main__":
    puertos = [int(p) for p in sys.argv[1:]] or [18531]
    for p in puertos[1:]:
        threading.Thread(target=ThreadingHTTPServer(("0.0.0.0", p), H).serve_forever, daemon=True).start()
    ThreadingHTTPServer(("0.0.0.0", puertos[0]), H).serve_forever()
