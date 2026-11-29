import subprocess, sys, pathlib, json
sys.path.insert(0, str(pathlib.Path(__file__).parent))
from mutants2d import M
WT = "/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-144d"
LOG = pathlib.Path(__file__).parent / "mut"
LOG.mkdir(exist_ok=True)
ENV = "source /Volumes/AgentWork/slip-helper/scripts/env.sh && cd " + WT + " && "
CAP = "/Volumes/AgentWork/slip-helper/scripts/capped-run.sh"
GROUPS = {
 "cli": ("cargo test -p slip_cli --test declare --no-run --message-format=json",
         [("declare", "slip_cli", [])]),
 "dig": ("cargo test -p slip_digest --lib --test rules --no-run --message-format=json",
         [("slip_digest", "slip_digest", ["records::tests"]), ("rules", "slip_digest", [])]),
 "digskip": ("cargo test -p slip_digest --lib --test rules --test records --no-run --message-format=json",
         [("slip_digest", "slip_digest", ["--skip", "counterfactual_oracle_toggles_key_cycle"]), ("rules", "slip_digest", []), ("records", "slip_digest", [])]),
 "own": ("cargo test -p slip_digest --lib --test rules --test records --no-run --message-format=json",
         [("slip_digest", "slip_digest", []), ("rules", "slip_digest", []), ("records", "slip_digest", [])]),
 "ownnc": ("cargo test -p slip_digest --lib --test rules --test records --no-run --message-format=json",
         [("slip_digest", "slip_digest", ["--nocapture"]), ("rules", "slip_digest", ["--nocapture"]), ("records", "slip_digest", ["--nocapture"])]),
}
def build(tag, grp):
    out = LOG / f"{tag}-build.log"
    r = subprocess.run(["bash", "-c", ENV + GROUPS[grp][0]], capture_output=True, text=True)
    out.write_text(r.stderr + "\n" + r.stdout)
    exes = {}
    for line in r.stdout.splitlines():
        try: m = json.loads(line)
        except Exception: continue
        if m.get("reason") == "compiler-artifact" and m.get("executable") and m.get("profile", {}).get("test"):
            exes[m["target"]["name"]] = m["executable"]
    return r.returncode, exes
def run(tag, grp, exes):
    res = []
    for name, pkg, args in GROUPS[grp][1]:
        exe = exes.get(name)
        if not exe: res.append(f"{name}=MISSING"); continue
        out = LOG / f"{tag}-{name}.log"
        r = subprocess.run(["bash", "-c", ENV + f"cd crates/{pkg} && {CAP} {exe} " + " ".join(args)],
                           stdout=open(out, "w"), stderr=subprocess.STDOUT)
        res.append(f"{name}={'pass' if r.returncode == 0 else 'FAIL(%d)' % r.returncode}")
    return res
sel = sys.argv[1:]
if sel and sel[0].startswith("base:"):
    grp = sel[0].split(":")[1]
    rc, exes = build("base-" + grp, grp); print("base", grp, rc, sorted(exes), flush=True)
    print("base", grp, " ".join(run("base-" + grp, grp, exes)), flush=True)
    sys.exit(0)
for mid, grp, f, old, new in M:
    if sel and mid not in sel: continue
    p = pathlib.Path(WT) / f
    src = p.read_text()
    if src.count(old) != 1:
        print(mid, "PATTERN COUNT", src.count(old), flush=True); continue
    p.write_text(src.replace(old, new))
    try:
        rc, exes = build(mid, grp)
        res = run(mid, grp, exes) if rc == 0 else [f"build=FAIL({rc})"]
    finally:
        subprocess.run(["git", "-C", WT, "checkout", "--", f], check=True)
    print(mid, " ".join(res), flush=True)
st = subprocess.run(["git", "-C", WT, "status", "--short"], capture_output=True, text=True).stdout
print("status:", repr(st), flush=True)
print("DONE", flush=True)
