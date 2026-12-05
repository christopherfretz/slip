# Neighbour-hunt generator for WP-268 FR4: family x spelling x entity x position x target.
# Mirrors `crates/slip_cli/tests/verify/wp268_neighbours.rs` (`source`) byte for byte.
import os, sys
FAM = {
    "unav": "availability(android, unavailable)",
    "sfut": "availability(android, strict, introduced=31)",
    "fut": "availability(android, introduced=31)",
    "bare": "availability",
    "err": 'error("boom")',
    "warn": 'warning("boom")',
    "reinit": "reinitializes",
    "tacq": "try_acquire_capability(true)",
    "tacqs": "try_acquire_shared_capability(true)",
    "ptt": "pointer_with_type_tag(mpi,1,2)",
    "att": "argument_with_type_tag(mpi,1,2)",
}
MFP = ["mfpvar", "mfpsm", "mfpfield", "mfpparam", "mfptd", "mfpalias", "mfplocal"]
SPELL = ["gnu", "cxxgnu", "cxxclang", "pragma"]
TGT = {"xa": "x86_64-linux-android30", "aa": "aarch64-linux-android30",
       "xl": "x86_64-unknown-linux-gnu", "al": "aarch64-unknown-linux-gnu"}
SUBJ = {"fn": "function", "var": "variable(is_global)", "rec": "record", "enr": "enum_constant", "ns": "namespace"}
ENT = ["fn", "var", "rec", "enr", "ns"]
POS = {"fn": ["first", "redb", "reda", "def"], "var": ["first", "redb", "reda", "def"],
       "rec": ["first", "redb", "reda", "def"], "enr": ["def"], "ns": ["first", "redb", "reda"]}
POS.update({m: ["def"] for m in ["mfpvar", "mfpsm", "mfpfield", "mfpparam", "mfptd", "mfpalias", "mfplocal"]})

def source(fam, sp, ent, pos, ns, attributed):
    a = FAM[fam]
    written = {"gnu": f"__attribute__(({a}))", "cxxgnu": f"[[gnu::{a}]]", "cxxclang": f"[[clang::{a}]]"}.get(sp)
    def plain(body):
        return f"namespace {ns} {{ {body} }}\n"
    def block(body, with_attr):
        if not attributed: return plain(body)
        if sp == "pragma":
            return (f"#pragma clang attribute push(__attribute__(({a})), apply_to = {SUBJ[ent]})\n"
                    f"{plain(body)}#pragma clang attribute pop\n")
        return with_attr(written)
    if ent.startswith("mfp"):
        w = f"{written} " if attributed else ""
        m = "int (S::*p)(void*, int)"
        body = {
            "mfpvar": (f"{w}{m};", f"{ns}::p != nullptr"),
            "mfpsm": (f"struct T {{ {w}static {m}; }}; {m.replace('*p', '*T::p')} = nullptr;", f"{ns}::T::p != nullptr"),
            "mfpfield": (f"struct T {{ {w}{m}; }};", f"{ns}::T{{nullptr}}.p != nullptr"),
            "mfpparam": (f"int f({w}{m}) {{ return p != nullptr; }}", f"{ns}::f(nullptr)"),
            "mfptd": (f"{w}typedef int (S::*P)(void*, int);", f"{ns}::P{{}} != nullptr"),
            "mfpalias": (f"using P {w}= int (S::*)(void*, int);", f"{ns}::P{{}} != nullptr"),
            "mfplocal": (f"int f() {{ {w}{m} = nullptr; return p != nullptr; }}", f"{ns}::f()"),
        }[ent]
        return f"struct S;\n{plain(body[0])}int u() {{ return {body[1]}; }}\n"
    if ent == "fn":
        use = f"int u() {{ return {ns}::a(); }}\n"
        decl = block("int a();", lambda w: plain(f"{w} int a();"))
        if pos == "first": return decl + use
        if pos == "redb": return plain("int a();") + decl + use
        if pos == "reda": return plain("int a();") + use + decl
        return block("int a() { return 1; }", lambda w: plain(f"{w} int a() {{ return 1; }}")) + use
    if ent == "var":
        use = f"int u() {{ return {ns}::v; }}\n"
        decl = block("extern int v;", lambda w: plain(f"{w} extern int v;"))
        if pos == "first": return decl + use
        if pos == "redb": return plain("extern int v;") + decl + use
        if pos == "reda": return plain("extern int v;") + use + decl
        return block("int v = 1;", lambda w: plain(f"{w} int v = 1;")) + use
    if ent == "rec":
        use = f"int u() {{ {ns}::S s{{1}}; return s.x; }}\n"
        fwd = block("struct S;", lambda w: plain(f"struct {w} S;"))
        full = block("struct S { int x; };", lambda w: plain(f"struct {w} S {{ int x; }};"))
        if pos == "first": return fwd + plain("struct S { int x; };") + use
        if pos == "redb": return plain("struct S;") + full + use
        if pos == "reda": return plain("struct S { int x; };") + use + fwd
        return full + use
    if ent == "enr":
        return block("enum E { e };", lambda w: plain(f"enum E {{ e {w} }};")) + f"int u() {{ return {ns}::e; }}\n"
    if ent == "ns":
        use = f"int u() {{ return {ns}::a(); }}\n"
        def opening(body):
            return block(body, lambda w: (f"namespace {w} {ns} {{ {body} }}\n" if w.startswith("[[")
                                          else f"namespace {ns} {w} {{ {body} }}\n"))
        if pos == "first": return opening("int a();") + use
        if pos == "redb": return plain("int a();") + opening("int b();") + use
        return plain("int a();") + use + opening("int b();")

def keys():
    for fam in FAM:
        for sp in SPELL:
            if fam in ("ptt", "att") and sp in ("cxxgnu", "pragma"): continue
            for ent in (MFP if fam in ("ptt", "att") else ENT):
                for pos in POS[ent]:
                    for t in TGT:
                        yield f"{fam}-{sp}-{ent}-{pos}-{t}", fam, sp, ent, pos, t

if __name__ == "__main__":
    OUT = sys.argv[1]; n = 0
    for key, fam, sp, ent, pos, t in keys():
        dd = os.path.join(OUT, key)
        os.makedirs(dd + "/pre", exist_ok=True); os.makedirs(dd + "/post", exist_ok=True)
        open(dd + "/pre/m.cpp", "w").write(source(fam, sp, ent, pos, "legacy", False))
        open(dd + "/post/m.cpp", "w").write(source(fam, sp, ent, pos, "acme", True))
        open(dd + "/flags", "w").write(f"--target={TGT[t]}\n")
        n += 1
    print(n)
