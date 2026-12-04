#!/usr/bin/env python3
# Probe gate: A0 -> E; B with the wrapper; records only in memory. Variants by argv[1].
import json, os, socket, subprocess, sys, threading
variant = sys.argv[1]; ws = sys.argv[2]; here = os.path.dirname(os.path.abspath(__file__))
triple = [l.split()[1] for l in subprocess.run(["rustc","-vV"],capture_output=True,text=True).stdout.splitlines() if l.startswith("host:")][0]
var = "CARGO_TARGET_" + triple.upper().replace("-","_") + "_RUNNER"
env = dict(os.environ); env.pop(var, None); env["SLIP_REQUIRE_ALL"] = "1"
a0 = subprocess.run(["cargo","test","--no-run","--message-format=json"],cwd=ws,env=env,capture_output=True,text=True,stdin=subprocess.DEVNULL)
E = set()
for l in a0.stdout.splitlines():
    try: m = json.loads(l)
    except Exception: continue
    if m.get("reason")=="compiler-artifact" and m.get("profile",{}).get("test") and m.get("executable"): E.add(m["executable"])
sockdir = os.path.join(os.path.dirname(ws), "s-" + os.urandom(4).hex()); os.mkdir(sockdir, 0o700)
path = os.path.join(sockdir, "s"); srv = socket.socket(socket.AF_UNIX); srv.bind(path); srv.listen(64)
token = os.urandom(8).hex(); R = {}; inplace = []; poison = []; order = []
def serve():
    while True:
        try: c, _ = srv.accept()
        except OSError: return
        try:
            req = json.loads(c.makefile().readline())
            hits = [a for a in req["argv"] if a in E]
            if req["token"] != token: poison.append("token"); c.sendall(b"F")
            elif len(hits)==1:
                if hits[0] in R: poison.append("duplicate "+hits[0]); c.sendall(b"F")
                else: R[hits[0]] = req; order.append("E"); c.sendall(b"P")
            else: inplace.append(req["argv"][0]); order.append("inplace"); c.sendall(b"R")
        except Exception as e: poison.append(repr(e))
        finally: c.close()
t = threading.Thread(target=serve, daemon=True); t.start()
if variant == "unlinked": os.unlink(path)
benv = dict(env); benv[var] = f"python3 {here}/wrap.py"; benv["PROBE_PLAN"] = path; benv["PROBE_TOKEN"] = token
if variant == "badtoken": benv["PROBE_TOKEN"] = "x"
if variant == "docrm": benv["PROBE_DOC_RM"] = sockdir
b = subprocess.run(["cargo","test","--no-fail-fast","--","--show-output"],cwd=ws,env=benv,capture_output=True,text=True,stdin=subprocess.DEVNULL)
srv.close()
ref = subprocess.run(["cargo","test","--no-fail-fast","--","--show-output"],cwd=ws,env=env,capture_output=True,text=True,stdin=subprocess.DEVNULL)
print(f"== {variant}: |E|={len(E)} |R|={len(R)} R==E:{set(R)==E} inplace={len(inplace)} poison={poison} B_exit={b.returncode} ref_exit={ref.returncode} order={''.join('E' if o=='E' else 'd' for o in order)}")
if set(R)==E and not poison:
    st = [subprocess.run(R[e]['argv'],cwd=R[e]['cwd'],env=env,stdin=subprocess.DEVNULL,capture_output=True).returncode for e in sorted(E)]
    print(f"   replay statuses={st} gate_ok={b.returncode==0 and all(s==0 for s in st)}")
else:
    print(f"   attempt void or poisoned: {'FAILED (poison)' if poison else 'plain rerun; verdict = cargo exit ' + str(ref.returncode)}")
