"""select.py : the 104 units and the 318 owned files, from ROOT, WORK and the log of `make BasicTests` in LOGS (standin.md, 1.4)."""
import concurrent.futures, json, os, re, shlex, subprocess
root, work, logs = (os.path.realpath(os.environ[k]) for k in ("ROOT", "WORK", "LOGS"))
by_obj = {e["output"]: e for e in json.load(open(os.path.join(root, "build", "compile_commands.json"))) if e.get("output")}
objs = list(dict.fromkeys(re.findall(r"Building (?:CXX|C) object (\S+)", open(logs + "/make-BasicTests.log", errors="replace").read())))
units = [by_obj[o] for o in objs if o in by_obj and "/src/clang/" in by_obj[o]["file"]
         and "clang-tblgen" not in o and "/utils/TableGen/" not in by_obj[o]["file"]]
print("objects", len(objs), "in the database", sum(o in by_obj for o in objs), "units", len(units))
assert len(units) == 104, len(units)
def deps_of(e):
    argv = list(e["arguments"]) if "arguments" in e else shlex.split(e["command"]); out, skip = [], False
    for a in argv:
        if skip: skip = False; continue
        if a in ("-o", "-MF", "-MT", "-MQ"): skip = True; continue
        if a not in ("-c", "-MD", "-MMD", "-MP"): out.append(a)
    t = subprocess.run(out + ["-M"], cwd=e["directory"], capture_output=True, text=True, check=True).stdout
    paths = (os.path.normpath(os.path.join(e["directory"], x)) for x in t.replace("\\\n", " ").split(":", 1)[-1].split())
    return {p[len(root) + 1:] for p in paths if p.startswith(root + "/")}
src, gen = set(), set()
with concurrent.futures.ThreadPoolExecutor(int(os.environ.get("TM_JOBS_SLOTS", "4"))) as ex:
    for d in ex.map(deps_of, units):
        src |= {r for r in d if r.startswith("src/clang/")}; gen |= {r for r in d if r.startswith("build/tools/clang/")}
print("owned files", len(src), "+", len(gen))
assert (len(src), len(gen)) == (283, 35), (len(src), len(gen))
json.dump(units, open(work + "/compile_commands.json", "w"), indent=2)
json.dump({"root": root, "clang_units": len(units), "owned_src_clang": sorted(src), "owned_build_clang": sorted(gen)},
          open(work + "/closure-meta.json", "w"), indent=2)
