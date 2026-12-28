import http.server, os, sys
os.chdir(os.path.join(os.path.dirname(__file__), "site"))
class H(http.server.SimpleHTTPRequestHandler):
    def do_GET(self):
        if self.path == "/old": self.send_response(301); self.send_header("Location", "/older"); self.end_headers(); return
        if self.path == "/older": self.send_response(302); self.send_header("Location", "/"); self.end_headers(); return
        if self.path == "/pricing": self.send_response(500); self.end_headers(); return
        return super().do_GET()
    def log_message(self, *a): pass
http.server.ThreadingHTTPServer(("127.0.0.1", 8765), H).serve_forever()
