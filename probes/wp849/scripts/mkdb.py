import concurrent.futures, json, os, re, shlex, subprocess

root = os.path.realpath(os.environ["ROOT"])
work = os.path.realpath(os.environ["WORK"])
logs = os.path.realpath(os.environ["LOGS"])

full_cdb = json.load(open(os.path.join(root, "build", "compile_commands.json")))
by_obj = {e["output"]: e for e in full_cdb if e.get("output")}

objs, seen = [], set()
pat = re.compile(r"Building (?:CXX|C) object (\S+)")
for line in open(os.path.join(logs, "make-BasicTests.log"), errors="replace"):
    m = pat.search(line)
    if m and m.group(1) not in seen:
        seen.add(m.group(1))
        objs.append(m.group(1))

clang_units = [
    by_obj[o] for o in objs
    if o in by_obj
    and "/src/clang/" in by_obj[o]["file"]
    and "clang-tblgen" not in by_obj[o].get("output", "")
    and "/utils/TableGen/" not in by_obj[o]["file"]
]
assert len(clang_units) == 104, len(clang_units)

def deps_of(entry):
    argv = list(entry["arguments"]) if "arguments" in entry else shlex.split(entry["command"])
    out, skip = [], False
    for a in argv:
        if skip:
            skip = False; continue
        if a in ("-o", "-MF", "-MT", "-MQ"):
            skip = True; continue
        if a in ("-c", "-MD", "-MMD", "-MP"):
            continue
        out.append(a)
    out.append("-M")
    p = subprocess.run(out, cwd=entry["directory"], capture_output=True, text=True, check=True)
    text = p.stdout.replace("\\\n", " ").split(":", 1)[-1]
    pref = root + "/"
    return {
        ap[len(pref):]
        for tok in text.split()
        for ap in (os.path.normpath(os.path.join(entry["directory"], tok)),)
        if ap.startswith(pref)
    }

owned_src, owned_build = set(), set()
with concurrent.futures.ThreadPoolExecutor(max_workers=8) as ex:
    for deps in ex.map(deps_of, clang_units):
        for rel in deps:
            if rel.startswith("src/clang/"):
                owned_src.add(rel)
            elif rel.startswith("build/tools/clang/"):
                owned_build.add(rel)

assert len(owned_src) == 283 and len(owned_build) == 35, (len(owned_src), len(owned_build))
json.dump(clang_units, open(os.path.join(work, "compile_commands.json"), "w"), indent=2)
json.dump({
    "root": root,
    "clang_units": len(clang_units),
    "owned_src_clang": sorted(owned_src),
    "owned_build_clang": sorted(owned_build),
}, open(os.path.join(work, "closure-meta.json"), "w"), indent=2)
