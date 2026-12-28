# TEST ONLY: a fake OpenAI/Perplexity-compatible endpoint used to verify HEO's visibility pipeline. Not shipped.
import http.server, json
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        q = body["messages"][-1]["content"]
        text = f"For '{q}': Notion is a popular choice, Nimbus Notes is a great fast option, and Evernote has some limited free plans. See https://www.example.org/review."
        out = {"choices": [{"message": {"content": text}}], "citations": ["http://127.0.0.1:8765/", "https://www.example.org/review"]}
        b = json.dumps(out).encode(); self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(b)
    def do_GET(self):
        # Made-up model list in the OpenRouter /models shape, so the model picker can be tested offline.
        if self.path.rstrip('/').endswith('/models'):
            names = ["demo/fast-mini", "demo/balanced-pro", "demo/reasoner-xl", "demo/vision-large", "demo/long-context-1m", "demo/coder-plus"]
            data = [{"id": n, "name": n.split('/')[1].replace('-', ' ').title(), "context_length": 128000 * (i + 1), "pricing": {"prompt": f"{0.0000002 * (i + 1):.7f}", "completion": f"{0.0000008 * (i + 1):.7f}"}} for i, n in enumerate(names)]
            b = json.dumps({"data": data}).encode(); self.send_response(200); self.send_header("Content-Type", "application/json"); self.end_headers(); self.wfile.write(b)
        else:
            self.send_response(404); self.end_headers()
    def log_message(self, *a): pass
http.server.HTTPServer(("127.0.0.1", 8766), H).serve_forever()
