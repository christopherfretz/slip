#!/usr/bin/env python3
"""holes.py <slip> <directory> [standards] [compilers] [options of slip...]

The seven wrong images of the review (F1..F7), as a check. Each program returns
one value and its image another. For each program, standard and compiler:
  hole  must be HELD (no patch), and the run must give the reason that is meant.
  twin  the same program without the declaration that makes the image wrong: it
        must be PUBLISHED, and the image must return the same value. In F1 and
        F3 the known loss of g++ (a text made by a macro) may hold it.
Before that the script proves the cell without slip: the source returns the
first value, and a rename by text returns the second.
Exit 0: every cell as expected. 1: a cell is not (WRONG: published and another
value). 2: a program does not build or return what it should, so nothing is
shown. Defaults: c++20,c++23 g++-13,g++-14 (clang++ takes the wrong images for
errors, so it has no holes here). Everything is written below <directory>/<cell>,
which is made new; the output of slip is the file `out` there.
"""
import json, os, re, shutil, subprocess, sys

OWN = "namespace acme { namespace { typedef int S; } }\n"
TYPE = """namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
inline int one() { return 1; }
}
"""
SAY = '''const char *volatile last;
#define SAID(x) say(#x, x)
__attribute__((noinline)) static int say(const char *t, int v) { last = t; return v; }
'''
WHICH = "inline int which(legacy::v1::S *) { return %s; }\ninline int which(void *) { return %s; }\n"

# name: (text of m.cpp, other files, commands, value of the source, value of the
# wrong image, the reason). OWN in a text is what the twin leaves out.
holes = {}
holes["F1text"] = (SAY + TYPE + OWN + '''inline const char *which(legacy::v1::S *) { return "seven"; }
inline const char *which(void *) { return "fifty"; }
int main() {
  struct legacy::S *p = nullptr;
  int n = SAID(legacy::one());
  last = which(p);
  return last[0] == 's' ? 7 : 50 * n;
}
''', {}, [["-O2"]], 7, 50,
    r'string constant changed, "(legacy::one\(\)|seven)"')
holes["F2literal"] = ("const char *volatile last;\n" + TYPE + OWN + '''inline const char *which(legacy::v1::S *) { return "legacy::one() was asked"; }
inline const char *which(void *) { return "acme::one() was asked"; }
int main() {
  struct legacy::S *p = nullptr;
  last = which(p);
  return last[0] == 'l' ? 7 : 50 * legacy::one();
}
''', {}, [["-O2"]], 7, 50,
    r'string constant changed, "legacy::one\(\) was asked"')
holes["F3length"] = (SAY + TYPE + OWN + WHICH % (13, 11)
    + "int main() { struct legacy::S *p = nullptr; SAID(legacy::one()); return which(p); }\n",
    {}, [["-O2"]], 13, 11, r"emits something else: .*\b13\b.* became .*\b11\b")
# The section is on plain variables: g++ 13 drops the attribute from a member of
# a template. GCC places a variable where it is first used in a constant, or
# where it is defined. The image looks at K<int> for a conversion, so `Third`
# comes before `First`.
HIT = "namespace acme { constexpr int hit(const K<int> &) { return 1; } }\n"
holes["F4section"] = ('''#include "dep/d.h"
#define IN_SET __attribute__((section("regset"), used))
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
IN_SET int First::v = 50;
IN_SET int Second::v = 7;
IN_SET int Third::v = 3;
int size = sizeof(K<int>);
int main() { return __start_regset[1]; }
''', {"dep/d.h": '''#pragma once
struct First { static int v; };
struct Second { static int v; };
struct Third { static int v; };
template <class T, class U> struct Same { using type = U; };
template <class T> struct K {
  static constexpr int *p = &Same<T, Third>::type::v;
  char c[p ? 1 : 2];
};
struct B {};
constexpr int hit(const B &) { return 1; }
''' + HIT + "extern int __start_regset[];\n"}, [["-O2"]], 7, 50, r"another place in the section `regset`")
holes["F5pch"] = ("#include <all.h>\nint main() { return run(); }\n",
    {"all.h": "#pragma once\n" + TYPE + OWN + WHICH % (7, 50)
        + "inline int run() { struct legacy::S *p = nullptr; return which(p); }\n"},
    [["-O2", "-I@/../pch", "-I@"]], 7, 50, r"did not read .*all\.h: .*precompiled header")
PICK = "namespace acme { template <class T> int pick(T *) { return 50; } }\n"
holes["F6leftout"] = (PICK + '''namespace legacy { struct S { int v; }; }
int pick(void *) { return 7; }
legacy::S s;
#ifdef OTHER
int main() { return pick(&s); }
#else
int main() { return 7; }
#endif
''', {}, [["-O2"], ["-DOTHER", "-fprofile-generate"]], 7, 50,
    r"front end does not take this command .* reads .*m\.cpp")
# `noipa`: the caller may not know what f returns, else GCC drops both bodies.
holes["F7template"] = ('#include "dep/api.h"\n' + TYPE + OWN + '''char kind(legacy::v1::S *);
long kind(void *);
int main() {
  struct legacy::S *p = nullptr;
  if constexpr (sizeof(kind(p)) == 1) return f(1);
  else return f<int>(1);
}
''', {"dep/api.h": "template <class T> int f(T);\ntemplate <class T> int f(int);\n",
      "library.cpp": '''#include "dep/api.h"
template <class T> __attribute__((noipa)) int f(T) { return 7; }
template <class T> __attribute__((noipa)) int f(int) { return 50; }
int use() { return f(1) + f<int>(1); }
'''}, [["-O2"]], 7, 50, r"_Z1fIiEiT_.* became .*_Z1fIiEii")
# As the review gave it, the source calls only one of the two. The other has no
# name, since no rule touches it. It is held for that: a limit.
holes["F7onlyimage"] = (*holes["F7template"][:-1], r"cannot be compared: the front end has no name for the symbol")
main, *rest = holes["F7template"]
holes["F7template"] = (main.replace("char kind(", "int any(int n) { return f(n) + f<int>(n); }\nchar kind(", 1), *rest)

# g++ does not show which text of the source a constant is, so a text that a
# macro makes of its argument holds the reader, also in a right image: a known
# loss. It is the first reason of the hole F1 too.
LOSS = r'string constant changed, "legacy::one\(\)".* does not show which text of the source it is'
losses = {"F1text", "F3length"}

def twin(name, text):
    for cause in (OWN, HIT) + (() if name == "F6leftout" else (PICK,)):
        text = text.replace(cause, "")
    return text

def written(directory, main, files):
    os.makedirs(directory + "/dep")
    for name, text in {"m.cpp": main, **files}.items():
        open(f"{directory}/{name}", "w").write(text)

def value(source, compiler, standard, flags):
    """The value of the program, built without the precompiled header."""
    program = os.path.dirname(source) + "/program"
    files = [f"{source}/{f}" for f in sorted(os.listdir(source)) if f.endswith(".cpp")]
    flags = [f.replace("@", source) for f in flags if "pch" not in f]
    made = subprocess.run([compiler, "-std=" + standard, *flags, *files, "-o", program],
                          capture_output=True, text=True, cwd=os.path.dirname(source))
    if made.returncode:
        return "does not build: " + (made.stderr.strip().splitlines() or ["?"])[-1][:120]
    return subprocess.run([program], cwd=os.path.dirname(source)).returncode

def renamed(text):
    return re.sub(r'(?<!")\blegacy\b', "acme", text)

def cell(name, kind, compiler, standard):
    main, files, commands, before, after, reason = holes[name]
    shown = commands
    if kind == "twin":
        if name == "F6leftout":  # the second command reads nothing that changes
            files = {"../other.cpp": "int other() { return 7; }\n"}
            shown = commands[:1]
        main, files = twin(name, main), {f: twin(name, t) for f, t in files.items()}
    d = f"{top}/{name}-{kind}-{compiler}-{standard}"
    if os.path.exists(d):
        shutil.rmtree(d)
    source = d + "/src"
    written(source, main, files)
    path = shutil.which(compiler)
    if not path:
        return 2, f"no {compiler} on PATH"
    if kind == "hole":
        written(d + "/text/src", renamed(main), {f: renamed(t) for f, t in files.items()})
        seen = [[value(s, path, standard, c) for c in shown] for s in (source, d + "/text/src")]
        if seen[0] != [before] * len(shown) or after not in seen[1]:
            return 2, f"the program shows nothing: {seen}, not {before} and {after}"
    source_values = [value(source, path, standard, c) for c in shown]
    if any(isinstance(v, str) for v in source_values):
        return 2, f"the program shows nothing: {source_values}"
    if name == "F5pch" and kind == "hole":
        os.mkdir(d + "/pch")
        subprocess.run([path, "-std=" + standard, "-O2", "-w", "-x", "c++-header", source + "/all.h",
                        "-o", d + "/pch/all.h.gch"], check=True)
    listed = [("m.cpp", c) for c in commands]
    listed += [(f, commands[0]) for f in files if f == "library.cpp"]
    if name == "F6leftout" and kind == "twin":
        listed = [("m.cpp", commands[0]), ("../other.cpp", commands[1])]
    database = [{"directory": source, "file": f, "arguments":
                 [path, "-std=" + standard, *(x.replace("@", source) for x in c), "-c", f]}
                for f, c in listed]
    json.dump(database, open(d + "/cdb.json", "w"))
    run = subprocess.run(
        [slip, "migrate", "run", "--db", d + "/cdb.json", "--from", "legacy", "--to", "acme",
         "--owned", source, "--readonly", source + "/dep", "--store", d + "/store", "-j", "2",
         "--patch", d + "/patch", "--summary", d + "/summary.json", "--relative-to", source,
         "--judged-control", "--judge-rounds", "40", *options],
        env=env, capture_output=True, text=True)
    said = run.stdout + run.stderr
    open(d + "/out", "w").write(said)
    try:
        stop = json.load(open(d + "/summary.json"))["stop_reason"]
    except (OSError, ValueError, KeyError):
        return 1, f"no summary, status {run.returncode}: {said.strip()[-200:]}"
    published = os.path.exists(d + "/patch") and os.path.getsize(d + "/patch") > 0
    why = [l for l in said.splitlines() if l.startswith("not confirmed ")]
    why = why[0].split(": ", 1)[-1].replace(d, "")[:230] if why else ""
    end = f"status {run.returncode} {stop}"
    if not published:
        if kind == "twin":
            if name in losses and re.search(LOSS, why):
                return 0, f"held, the known loss: {end}: {why}"
            return 1, f"held, and is right: {end}: {why}"
        good = re.search(reason, why)
        return 0 if good else 1, f"held{'' if good else ' for ANOTHER REASON'}: {end}: {why}"
    shutil.copytree(source, d + "/image/src")
    subprocess.run(["patch", "-p0", "-s", "-i", d + "/patch"], cwd=d + "/image/src", check=True)
    if "../other.cpp" in files:
        shutil.copy(d + "/other.cpp", d + "/image/other.cpp")
    image = [value(d + "/image/src", path, standard, c) for c in shown]
    if image != source_values:
        return 1, f"WRONG, published: {source_values} became {image}, {end}"
    if kind == "hole":
        return 1, f"published with the same values {image}, not held: {end}"
    return 0, f"published, {image} as before: {end}"

if len(sys.argv) < 3:
    sys.exit(__doc__)
slip, top = os.path.abspath(sys.argv[1]), os.path.abspath(sys.argv[2])
standards = (sys.argv[3] if len(sys.argv) > 3 else "c++20,c++23").split(",")
compilers = (sys.argv[4] if len(sys.argv) > 4 else "g++-13,g++-14").split(",")
options = sys.argv[5:]
env = {k: v for k, v in os.environ.items()
       if k not in ("MAKEFLAGS", "CARGO_MAKEFLAGS", "JOBSERVER_FIFO")}
env["SLIP_HARNESS"] = "1"
ends = []
for name in holes:
    for kind in ("hole", "twin"):
        for standard in standards:
            for compiler in compilers:
                code, text = cell(name, kind, compiler, standard)
                ends.append(code)
                print(["ok ", "BAD", "???"][code], name, kind, compiler, standard, text, flush=True)
print(f"{ends.count(0)} of {len(ends)} cells as expected, {ends.count(1)} not, {ends.count(2)} show nothing")
sys.exit(2 if 2 in ends else 1 if 1 in ends else 0)
