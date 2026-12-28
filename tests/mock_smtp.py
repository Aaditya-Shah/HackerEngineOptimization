# TEST ONLY: a minimal SMTP server (no TLS) on 127.0.0.1:8768 that writes the last message to the path in argv[1].
import socketserver, sys
OUT = sys.argv[1]
class H(socketserver.StreamRequestHandler):
    def handle(self):
        w = lambda s: (self.wfile.write((s + "\r\n").encode()), self.wfile.flush())
        w("220 mock ESMTP")
        data, in_data = [], False
        for raw in self.rfile:
            line = raw.decode(errors="replace").rstrip("\r\n")
            if in_data:
                if line == ".":
                    open(OUT, "w").write("\n".join(data)); in_data = False; w("250 queued")
                else: data.append(line)
                continue
            cmd = line.split(" ")[0].upper()
            if cmd in ("EHLO", "HELO"): w("250-mock"); w("250 AUTH PLAIN LOGIN")
            elif cmd == "AUTH": w("235 ok")
            elif cmd in ("MAIL", "RCPT", "RSET", "NOOP"): w("250 ok")
            elif cmd == "DATA": in_data = True; w("354 go")
            elif cmd == "QUIT": w("221 bye"); return
            else: w("250 ok")
socketserver.ThreadingTCPServer.allow_reuse_address = True
socketserver.ThreadingTCPServer(("127.0.0.1", 8768), H).serve_forever()
