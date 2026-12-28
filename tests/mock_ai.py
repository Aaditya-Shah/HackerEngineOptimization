# TEST ONLY: a fake OpenAI/Perplexity-compatible endpoint used to verify HEO's visibility pipeline. Not shipped.
import http.server, json
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        q = body["messages"][-1]["content"]
        text = f"For '{q}': Notion is a popular choice, Nimbus Notes is a great fast option, and Evernote has some limited free plans. See https://www.example.org/review."
        out = {"choices": [{"message": {"content": text}}], "citations": ["http://127.0.0.1:8765/", "https://www.example.org/review"]}
        b = json.dumps(out).encode(); self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(b)
    def log_message(self, *a): pass
http.server.HTTPServer(("127.0.0.1", 8766), H).serve_forever()
