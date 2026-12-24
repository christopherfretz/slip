"""run.py <slip> <work dir>: runs the six programs in three modes at three
standards, prints the values before and after, the symbols of `kas<int>` after,
and whether the published image is the one kept here."""
import json, os, shutil, subprocess, sys

# A make jobserver of the calling shell is not for the tool.
ENV = {k: v for k, v in os.environ.items() if k not in ("MAKEFLAGS", "CARGO_MAKEFLAGS", "TM_JOBSERVER_FIFO", "SLIP_JOBSERVER_FIFO")}
ENV["SLIP_HARNESS"] = "1"
HERE = os.path.dirname(os.path.abspath(__file__))
SLIP, WORK = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
FORMS = sys.argv[3:] or ["policy", "read-only-macro", "nothing-stays", "extern-template", "owned-first", "library-first"]
COMPILERS = ["clang++-19", "clang++-22", "g++-13", "g++-14"]
MODES = {
    "ordinary": [],
    "ladders": ["--site-ladders", "--judge-rounds", "20"],
    "engine": ["--judged-control", "--judge-rounds", "40"],
}


def kept(form):
    at = f"{HERE}/{form}/image"
    return [os.path.relpath(os.path.join(d, f), at) for d, _, files in os.walk(at) for f in files]


def call(*a, **k):
    return subprocess.run(a, capture_output=True, text=True, **k)


def values(d, std):
    out = []
    for c in COMPILERS:
        exe = f"{d}/program"
        r = call(c, "-std=c++" + std, "-w", "-I" + d, d + "/b.cpp", d + "/m.cpp", "-o", exe)
        if r.returncode == 0:
            out.append(str(call(exe).returncode))
        else:
            out.append("no link" if "undefined reference" in r.stderr else "no compile")
    return " / ".join(out)


def symbols(d, std, c):
    out = []
    for u in "mb":
        call(c, "-std=c++" + std, "-w", "-I" + d, "-c", f"{d}/{u}.cpp", "-o", f"{d}/{u}.o", check=True)
        names = call("nm", f"{d}/{u}.o").stdout.splitlines()
        out += [f"{u}.o {n.split(None, 1)[1] if n[0] != ' ' else n.strip()}" for n in names if "3kas" in n and "ZZ" not in n and "ZG" not in n]
    return out


for form in FORMS:
    for std in ["17", "20", "23"]:
        for mode, args in MODES.items():
            r = f"{WORK}/{form}-{std}-{mode}"
            shutil.rmtree(r, ignore_errors=True)
            s = r + "/src"
            shutil.copytree(f"{HERE}/{form}/source", s)
            units = [{"directory": s, "file": f"{s}/{u}.cpp",
                      "arguments": ["clang++-19", "-std=c++" + std, "-I" + s, "-c", f"{s}/{u}.cpp"]} for u in "bm"]
            with open(r + "/db.json", "w") as f:
                json.dump(units, f)
            before = values(s, std)
            os.remove(s + "/program")
            policy = f"{HERE}/{form}/policy"
            extra = ["--policy", policy] if os.path.exists(policy) else []
            run = call(SLIP, "migrate", "run", "--from", "legacy", "--to", "acme", "-j", "2", "--closed-world",
                       *args, *extra, "--db", r + "/db.json", "--owned", s, "--readonly", s + "/dep",
                       "--store", r + "/store", "--summary", r + "/summary.json", "--relative-to", s, "--patch", r + "/patch", env=ENV)
            if run.returncode or not os.path.exists(r + "/summary.json"):
                sys.exit(f"{form} c++{std} {mode}: the run failed, exit {run.returncode}: {run.stderr[-400:]}")
            stop = json.load(open(r + "/summary.json"))["stop_reason"]
            row = f"{form} c++{std} {mode}: {stop}, before {before}"
            if not (os.path.exists(r + "/patch") and os.path.getsize(r + "/patch")):
                print(row + ", nothing published", flush=True)
                continue
            call("patch", "-s", "-p0", "-i", r + "/patch", cwd=s, check=True)
            same = all(open(f"{s}/{f}").read() == open(f"{HERE}/{form}/image/{f}").read() for f in kept(form)) \
                if os.path.isdir(f"{HERE}/{form}/image") else "no image kept"
            print(f"{row}, after {values(s, std)}, image as kept: {same}", flush=True)
            if mode == "ordinary" and std == "20":
                for c in COMPILERS:
                    print("    " + c, *symbols(s, std, c), sep="\n      ")
