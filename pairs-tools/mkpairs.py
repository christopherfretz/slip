"""mkpairs.py RUN_DIR PAIRS_DIR STD

Makes PAIRS_DIR (new) from the cases that published. RUN_DIR/cases is a copy of `cases/` in which `run.sh` ran each
case with the compiled comparison; STD is the standard it ran with. The `after` side is the `before` side with
`out/final.patch` applied by `git apply`. MOVE and NO are the maps, read off the published images."""
import json, re, os, shutil, subprocess, sys
run, out, std = sys.argv[1:]
MOVE = {  # images that leave something in `legacy`
 **{c: "move legacy -> acme: proj" for c in "p2 p3 p4 p5 p7 p10 p11 p12b p16c p16d p18 s3".split()},
 "c1": "move legacy -> acme: W, use",
 **{c: "move legacy::proj -> acme::proj: use" for c in ("p8", "p9")},
 **{c: "move legacy::proj -> acme::proj: Rec, It, use" for c in ("p13", "p13c")},
 "p16": "move legacy::proj -> acme::proj: Rec",
 "p17c": "move legacy::cfg -> acme::cfg: regAll",
}
WHY = "# map not expressible: %s"
NO = {
 "p14": "`legacy::proj::imp::R` stays; `A` of the same namespace moves, and so do `f`, `g` one level up. One `move` line takes direct members of one namespace, and `stay` takes only specializations.",
 "p14d": "`legacy::proj::sub::imp::R` stays; `A`, `B` of the same namespace move, and so does `f` one level up. One `move` line takes direct members of one namespace, and `stay` takes only specializations.",
}
NO["p14b"] = NO["p14"].replace("`A` of the same namespace moves", "`A`, `B` of the same namespace move")
NO["p14e"] = "`legacy::proj::sub::imp::R` and `legacy::proj::Ext` stay; `A`, `B` beside `R` move, and so do `f`, `g` two levels up. One `move` line takes direct members of one namespace, and `stay` takes only specializations."
os.makedirs(out)
for c in sorted(os.listdir(run + "/cases")):
    d = f"{run}/cases/{c}"
    if not os.path.isfile(d + "/out/final.patch") or not os.path.getsize(d + "/out/final.patch"):
        continue
    p = f"{out}/{c}"
    for side in ("before", "after"):
        for sub in ("src", "ro"):
            shutil.copytree(f"{d}/{sub}", f"{p}/{side}/{sub}")
    subprocess.run(["git", "apply", "--whitespace=nowarn", "-p0", d + "/out/final.patch"], cwd=p + "/after", check=True,
                   env={**os.environ, "GIT_CEILING_DIRECTORIES": os.path.realpath(out)})
    left = subprocess.run(["grep", "-rlw", "legacy", p + "/after"], capture_output=True, text=True).stdout.split()
    s = json.load(open(d + "/out/summary.json"))
    m = re.search(r"^1 reader\(s\): (\d) decided by the records, (\d) of them although a row stayed undecided; (\d) accepted by the compiled comparison; 0 refused$", open(d + "/out/log").read(), re.M)
    rec, own, comp = map(int, m.groups())
    assert rec + comp == 1, c
    by = "records" if rec else "compiled comparison, g++ 13.3.0"
    if own: by += " (the log: although a row stayed undecided)"
    if s["emitted_readers"]["printed_texts"]: by += " (the log: accepted 1 changed text of a printed macro argument)"
    known = c in MOVE or c in NO
    print(c, "| stayers", s["sides"]["stayers"].__len__(), "| left:", [os.path.relpath(x, p) for x in left], "| by", by, "" if known == bool(left) else "  <<< CHECK MAP")
    open(p + "/main", "w").write("src/a.cpp\n")
    open(p + "/args", "w").write(f"-std={std} -Iro\n")
    mp = WHY % NO[c] if c in NO else MOVE.get(c, "rename legacy -> acme")
    open(p + "/expect", "w").write(f"{mp}\n# accepted by: {by}\nunit equal\n")
    for side in ("before", "after"):
        r = subprocess.run(["g++-13", f"-std={std}", "-Iro", "-fsyntax-only", "src/a.cpp"], cwd=f"{p}/{side}", capture_output=True, text=True)
        if r.returncode: print("  g++ refuses", side, r.stderr[:300])
