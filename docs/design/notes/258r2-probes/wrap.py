#!/usr/bin/env python3
# Probe wrapper: asks the gate over a Unix socket; exits 0 only on an explicit ack.
import json, os, socket, sys
argv = sys.argv[1:]
try:
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.connect(os.environ["PROBE_PLAN"])
    s.sendall(json.dumps({"token": os.environ["PROBE_TOKEN"], "argv": argv, "cwd": os.getcwd()}).encode() + b"\n")
    s.shutdown(socket.SHUT_WR)
    reply = s.makefile().read().strip()
except Exception as e:
    sys.stderr.write(f"wrap: no gate: {e}\n"); sys.exit(2)
if reply == "P":
    sys.exit(0)
if reply == "R":
    env = dict(os.environ); env.pop("PROBE_PLAN", None); env.pop("PROBE_TOKEN", None)
    os.execvpe(argv[0], argv, env)
sys.exit(3)
