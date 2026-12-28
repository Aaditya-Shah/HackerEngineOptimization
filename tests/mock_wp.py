# TEST ONLY: a tiny fake WordPress REST API (posts, users/me) with Basic auth, used to verify HEO's
# propose -> publish -> rollback workflow. Not shipped. GET /_state returns the stored posts.
import base64, http.server, json, re
POSTS = {1: {"id": 1, "title": "Old title", "content": "<p>Hello</p>", "excerpt": "", "slug": "hello", "status": "publish"}}
AUTH = "Basic " + base64.b64encode(b"tester:abcd efgh").decode()
class H(http.server.BaseHTTPRequestHandler):
    def send(self, code, obj):
        b = json.dumps(obj).encode(); self.send_response(code); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(b)
    def wp(self, p):
        return {"id": p["id"], "link": f"http://127.0.0.1:8767/?p={p['id']}", "status": p["status"], "modified": "2026-12-28T00:00:00", "slug": p["slug"],
                "title": {"raw": p["title"]}, "content": {"raw": p["content"]}, "excerpt": {"raw": p["excerpt"]}}
    def authed(self):
        if self.path.startswith("/_"): return True
        if self.headers.get("Authorization") != AUTH: self.send(401, {"code": "rest_not_logged_in", "message": "You are not currently logged in."}); return False
        return True
    def do_GET(self):
        if not self.authed(): return
        if self.path.startswith("/_state"): return self.send(200, POSTS)
        if self.path.startswith("/wp-json/wp/v2/users/me"): return self.send(200, {"name": "Tester", "roles": ["editor"]})
        m = re.match(r"/wp-json/wp/v2/posts/(\d+)", self.path)
        if m: return self.send(200, self.wp(POSTS[int(m[1])])) if int(m[1]) in POSTS else self.send(404, {"message": "Invalid post ID."})
        if self.path.startswith("/wp-json/wp/v2/posts"): return self.send(200, [self.wp(p) for p in POSTS.values()])
        if self.path.startswith("/wp-json/wp/v2/pages"): return self.send(200, [])
        self.send(404, {"message": "no route"})
    def do_POST(self):
        if not self.authed(): return
        body = json.loads(self.rfile.read(int(self.headers.get("Content-Length", 0))) or b"{}")
        m = re.match(r"/(?:wp-json/wp/v2/posts|_set)/(\d+)", self.path)
        if m:
            p = POSTS[int(m[1])]
            for k, v in body.items(): p[k] = v
            return self.send(200, self.wp(p))
        if self.path.startswith("/wp-json/wp/v2/posts"):
            i = max(POSTS) + 1; POSTS[i] = {"id": i, "title": body.get("title", ""), "content": body.get("content", ""), "excerpt": "", "slug": f"p{i}", "status": body.get("status", "draft")}
            return self.send(201, self.wp(POSTS[i]))
        self.send(404, {"message": "no route"})
    def do_DELETE(self):
        if not self.authed(): return
        m = re.match(r"/wp-json/wp/v2/posts/(\d+)", self.path)
        if m and int(m[1]) in POSTS: POSTS[int(m[1])]["status"] = "trash"; return self.send(200, self.wp(POSTS[int(m[1])]))
        self.send(404, {"message": "no route"})
    def log_message(self, *a): pass
http.server.HTTPServer(("127.0.0.1", 8767), H).serve_forever()
