"""Moves `legacy` into the `acme` of a read-only header, and reports what each mode does.

SLIP=<slip binary> python3 run.py [name part...]

Every program is built and run with g++-13, g++-14 and clang++-19 before the move, for the
image written by hand, and for what each mode publishes.
"""
import json, os, pathlib, subprocess, sys, tempfile

SLIP = os.environ["SLIP"]
COMPILERS = ["g++-13", "g++-14", "clang++-19"]
MODES = {"engine": ["--judged-control", "--judge-rounds", "40"], "ladders": ["--site-ladders", "--judge-rounds", "10"], "ordinary": []}
ENV = {**os.environ, "SLIP_HARNESS": "1"}

# What the destination has, the line in `legacy` that names it, a use from outside, a use from inside.
FORMS = {
    "using-enum": ("enum class N { a = 7 };", "using enum ::acme::N;", "int(legacy::a)", "int(a)"),
    "using-enum-unscoped": ("enum N { a = 7 };", "using enum ::acme::N;", "int(legacy::a)", "int(a)"),
    "using-enum-elsewhere": ("} namespace other { enum class N { a = 7 };", "using enum ::other::N;", "int(legacy::a)", "int(a)"),
    "scoped-enumerator": ("enum class N { a = 7 };", "using ::acme::N::a;", "int(legacy::a)", "int(a)"),
    "enumerator-elsewhere": ("} namespace other { enum N { a = 7 };", "using ::other::a;", "int(legacy::a)", "int(a)"),
    "enumerator": ("enum N { a = 7 };", "using ::acme::a;", "int(legacy::a)", "int(a)"),
    "function": ("inline int a() { return 7; }", "using ::acme::a;", "legacy::a()", "a()"),
    "variable": ("inline int a = 7;", "using ::acme::a;", "legacy::a", "a"),
    "type": ("struct a { int v = 7; };", "using ::acme::a;", "legacy::a().v", "a().v"),
    # No using-declaration at all: the names are written with the destination's own name.
    "plain-enumerator": ("enum N { a = 7 };", "", "int(::acme::a)", "int(::acme::a)"),
    "plain-variable": ("inline int a = 7;", "", "::acme::a", "::acme::a"),
}
SINCE_CXX20 = {"using-enum", "using-enum-unscoped", "using-enum-elsewhere", "scoped-enumerator"}
MAIN = """#include "dep/acme.h"
namespace legacy { %s }
%s
namespace legacy { inline int same() { return 0; } }
int far();
int main() { return use() + legacy::same() + far(); }
"""
FAR = """namespace legacy { inline int other() { return 0; } }
int far() { return legacy::other(); }
"""


def program(form, where):
    dep, using, outside, inside = FORMS[form]
    use = {
        "outside": f"int use() {{ return {outside}; }}",
        "inside": f"namespace legacy {{ inline int own() {{ return {inside}; }} }}\nint use() {{ return legacy::own(); }}",
        "none": "int use() { return 7; }",
    }[where]
    return {"dep/acme.h": "namespace acme { %s }\n" % dep, "m.cpp": MAIN % (using, use), "far.cpp": FAR}


def sh(args, cwd):
    return subprocess.run(list(map(str, args)), cwd=cwd, capture_output=True, text=True, env=ENV)


def write(root, files):
    for name, text in files.items():
        (root / name).parent.mkdir(parents=True, exist_ok=True)
        (root / name).write_text(text)


def values(root, std):
    out = []
    for cc in COMPILERS:
        built = sh([cc, f"-std={std}", "-w", "m.cpp", "far.cpp", "-o", "../prog"], root)
        out.append("error" if built.returncode else sh(["../prog"], root).returncode)
    return out


def verify(work, std):
    plan = next(l.split()[1] for l in sh([SLIP, "parse", "-j", "1", "--db", "cdb.json", "--store", "st", "--owned", "s", "--readonly", "s/dep"], work).stdout.splitlines() if l.startswith("plan "))
    image = ["--root", "s", "--post", "post"]
    (work / "rule").write_text("relocate legacy => :: acme\n")
    sh([SLIP, "declare", "--plan", plan, "--store", "st", "--from", "rule", "--out", "decl", "--owned", "s", "--readonly", "s/dep", *image], work)
    sh([SLIP, "verify", "-j", "1", "--plan", plan, "--store", "st", *image, "--declared", "decl", "--report", "verify.json"], work)
    report = json.loads((work / "verify.json").read_text())
    return report["verdict"], [f"{g['kind']} {g['name']}: {g['field']}" for g in report["findings"]["groups"]]


def refusals(summary, store):
    said = []
    for r in summary.get("rounds", []):
        for field in ("block_refusals", "requalify_refusals"):
            for k, n in (r.get(field) or {}).items():
                said.append(f"round {r.get('round')}: {k} {n}")
    for path in sorted(store.glob("pins-explain.*")):
        for line in path.read_text().splitlines():
            if line.startswith("site\t"):
                f = line.split("\t")
                why = [x for x in f[4:] if x.startswith(("none=", "spell="))]
                said.append(f"{path.name}: {f[2]} at bytes {f[4]}-{f[5]} of {pathlib.Path(f[3]).name}: {' '.join(why)}")
    return said


def migrate(work, mode, std):
    out = work / mode
    out.mkdir()
    sh([SLIP, "migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme", "--db", "cdb.json", "--owned", "s", "--readonly", "s/dep", "--store", out / "st",
            "--summary", out / "summary.json", "--patch", out / "patch", "--relative-to", "s", *MODES[mode]], work)
    summary = json.loads((out / "summary.json").read_text())
    patch = (out / "patch").read_text() if (out / "patch").exists() else ""
    got = None
    if patch:
        write(out / "image", {p.relative_to(work / "s").as_posix(): p.read_text() for p in (work / "s").rglob("*") if p.is_file()})
        assert sh(["patch", "-s", "-p0", "-i", out / "patch"], out / "image").returncode == 0
        got = values(out / "image", std)
    units = {pathlib.Path(u["main_path"]).name: u["final_refusal_reasons"] for u in summary["units"] if u["final_refusal_reasons"]}
    return summary["stop_reason"], patch, got, refusals(summary, out / "st") + [f"{n}: {', '.join(r)}" for n, r in units.items()]


def main():
    keep = pathlib.Path(tempfile.mkdtemp(prefix="using-"))
    print("scratch", keep, file=sys.stderr)
    for form in FORMS:
        for where in ("outside", "inside", "none"):
            for std in ("c++17", "c++20", "c++23"):
                name = f"{form}/{where}/{std}"
                if form in SINCE_CXX20 and std == "c++17" or not all(p in name for p in sys.argv[1:]):
                    continue
                work = keep / name.replace("/", "-")
                files = program(form, where)
                write(work / "s", files)
                write(work / "post", {k: t if k.startswith("dep") else t.replace("legacy", "acme") for k, t in files.items()})
                (work / "cdb.json").write_text(json.dumps([{"directory": str(work / "s"), "file": f, "arguments": ["clang++", f"-std={std}", "-c", f]} for f in ("m.cpp", "far.cpp")]))
                verdict, findings = verify(work, std)
                print(f"{name}: source {values(work / 's', std)}, image by hand {values(work / 'post', std)}, verify {verdict}")
                for line in findings:
                    print("     ", line)
                for mode in MODES:
                    stop, patch, got, said = migrate(work, mode, std)
                    print(f"  {mode}: {stop}, published {got if patch else 'nothing'}")
                    for line in patch.splitlines():
                        if line.startswith("+") and not line.startswith("+++"):
                            print("     ", line)
                    for line in said:
                        print("     ", line)


main()
