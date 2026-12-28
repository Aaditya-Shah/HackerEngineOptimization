# TEST/DEMO ONLY: serves tests/site as the made-up shop "nimbusnotes.example" on 127.0.0.1:80 for UI screenshots.
# Map the name first:  echo "127.0.0.1 nimbusnotes.example" >> /etc/hosts
import http.server, os, shutil, tempfile
src = os.path.join(os.path.dirname(os.path.abspath(__file__)), "site")
dst = tempfile.mkdtemp(prefix="heo-demo-site-")
for root, _, files in os.walk(src):
    for f in files:
        rel = os.path.relpath(os.path.join(root, f), src); out = os.path.join(dst, rel)
        os.makedirs(os.path.dirname(out), exist_ok=True)
        data = open(os.path.join(root, f), "rb").read().replace(b"127.0.0.1:8765", b"nimbusnotes.example")
        open(out, "wb").write(data)
os.chdir(dst)
class H(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/old": self.send_response(301); self.send_header("Location", "/older"); self.end_headers(); return
        if self.path == "/older": self.send_response(302); self.send_header("Location", "/"); self.end_headers(); return
        if self.path == "/pricing": self.send_response(500); self.end_headers(); return
        return super().do_GET()
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 80), H).serve_forever()
