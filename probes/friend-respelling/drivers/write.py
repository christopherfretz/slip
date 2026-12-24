"""Writes the programs of values.py, friend_only.py and using_left.py as files, and the table of the forms from forms.json.
usage: python3 write.py values <directory> | python3 write.py table <forms.json> [more .json ...]"""
import json, pathlib, sys
def programs(out):
    import values, using_left, friend_only
    V, U, O = values.C, using_left.C, friend_only.C
    k = list(V)
    pick = {"1-lookup-through-an-argument": [k[2], k[3], k[4], k[5]], "2-a-name-becomes-visible": [k[0], k[1]], "3-default-argument": [k[9]], "4-a-template-takes-the-friendship": [k[6], k[7], k[10]], "5-friend-not-respelled": [k[8]]}
    def put(d, c, img):
        for f, t in {"dep/dep.h": "#pragma once\n" + c["dep"] + ((c["dep1"] or "").strip("\n") and c["dep1"]), "s.h": '#pragma once\n#include "dep/dep.h"\n' + img[0], "a.cpp": img[1], "b.cpp": img[2], **(img[3] if len(img) > 3 else {})}.items():
            (d / f).parent.mkdir(parents=True, exist_ok=True); (d / f).write_text(t)
    slug = lambda s: "-".join("".join(ch if ch.isalnum() else " " for ch in s).split())
    for way, names in pick.items():
        for n in names:
            d = out / way / slug(n.split(" ", 1)[1] if n[0].isdigit() else n)
            put(d / "before", V[n], V[n]["pre"])
            for l, p in V[n]["posts"].items(): put(d / ("after-" + slug(l)), V[n], p)
            for u, base in (("X3", k[2]), ("X3b", k[3]), ("X3c", k[4])):
                if base == n: put(d / "after-using-declaration-left-right", V[n], list(U[u]["posts"].values())[0])
def table(files):
    cols = [f"{c} {s}" for c in ("clang++-19", "g++-13", "g++-14") for s in (17, 20, 23)]
    print("| Form | Image | " + " | ".join(c.replace("clang++-", "cl").replace("g++-", "g") for c in cols) + " | verify 17/20/23 |\n|" + "---|" * (len(cols) + 3))
    err = {}
    def cell(b):
        if b is None: return "-"
        return "**E**" if b.startswith("ERR") else b
    for f in files:
        rs = json.load(open(f)); by = {}
        for r in rs: by.setdefault(r["name"], {})[r["dep"]] = r
        for n, ds in by.items():
            r = ds["closed"]; same = all([{l: {k: cell(v) for k, v in p["build"].items()} for l, p in x["posts"].items()} for x in ds.values()][0] == y for y in [{l: {k: cell(v) for k, v in p["build"].items()} for l, p in x["posts"].items()} for x in ds.values()])
            print(f"| {n}{'' if same else ' (DIFFERS between dependencies)'} | before | " + " | ".join(cell(r["pre"].get(c)) for c in cols) + " | |")
            for l, p in r["posts"].items():
                v = {s: x[0].split(" {")[0].split(" (")[0] + (": " + "; ".join(dict.fromkeys(q.replace("|", "\\|") for q in x[1] if not q.startswith("observer")))[:170] if x[1] else "") for s, x in p["verify"].items()}
                print(f"| | {l} | " + " | ".join(cell(p["build"].get(c)) for c in cols) + " | " + " / ".join(dict.fromkeys(v.values())) + " |")
                for c, b in p["build"].items():
                    if b.startswith("ERR"): err.setdefault((n, l), {}).setdefault(c.split("-")[0], b[4:])
    print("\n`E`, the first error (dependency that does not open `acme`):\n")
    for (n, l), e in err.items(): print(f"- {n}, {l}: " + "; ".join(f"{c}: `{m}`" for c, m in e.items()))
if __name__ == "__main__":
    sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
    programs(pathlib.Path(sys.argv[2])) if sys.argv[1] == "values" else table(sys.argv[2:])
