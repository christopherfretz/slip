#!/usr/bin/env python3
"""hand2.py <slip> <out dir> [case prefix]: hand-written image pairs -> clang (compile, link, run) and `slip verify --post`."""
import json,pathlib,shutil,subprocess,sys
slip,out=sys.argv[1],pathlib.Path(sys.argv[2])
G="namespace %s { inline int g() { return 0; } }\n"; N="namespace %s { namespace n { inline int g() { return 0; } } }\n"
I="namespace %s { inline namespace v1 { inline int g() { return 0; } } }\n"; IN="namespace %s { namespace n { inline namespace v1 { inline int g() { return 0; } } } }\n"
DEP="namespace legacy { namespace detail { inline int g() { return 0; } } }\n"; M="int main() { return al::g(); }\n"
E="namespace %s { enum class E { a, b }; }\nnamespace %s { using enum E; inline int f() { return a == E::a ? 0 : 1; } }\nint main() { return %s::f(); }\n"
D={ # name: (dep, pre, post, kept)
"s1-root":("",G%"legacy"+"namespace al = legacy;\n"+M,G%"acme"+"namespace al = acme;\n"+M,[]),
"s1-root-unused":("",G%"legacy"+"namespace al = legacy;\nint main() { return legacy::g(); }\n",G%"acme"+"namespace al = acme;\nint main() { return acme::g(); }\n",[]),
"s1-nested":("",N%"legacy"+"namespace al = legacy::n;\n"+M,N%"acme"+"namespace al = acme::n;\n"+M,[]),
"s1-alias-of-alias":("",N%"legacy"+"namespace b = legacy;\nnamespace al = b::n;\n"+M,N%"acme"+"namespace b = acme;\nnamespace al = b::n;\n"+M,[]),
"s1-alias-of-alias-plain":("",G%"legacy"+"namespace b = legacy;\nnamespace al = b;\n"+M,G%"acme"+"namespace b = acme;\nnamespace al = b;\n"+M,[]),
"s1-inline-target":("",I%"legacy"+"namespace al = legacy::v1;\n"+M,I%"acme"+"namespace al = acme::v1;\n"+M,[]),
"s1-in-other-ns":("",G%"legacy"+"namespace oth { namespace al = legacy; }\nint main() { return oth::al::g(); }\n",G%"acme"+"namespace oth { namespace al = acme; }\nint main() { return oth::al::g(); }\n",[]),
"s1-block-scope":("",G%"legacy"+"int main() { namespace al = legacy; return al::g(); }\n",G%"acme"+"int main() { namespace al = acme; return al::g(); }\n",[]),
"s1-in-root-to-root-nested":("",N%"legacy"+"namespace legacy { namespace al = n; }\nint main() { return legacy::al::g(); }\n",N%"acme"+"namespace acme { namespace al = n; }\nint main() { return acme::al::g(); }\n",[]),
"x1-wrong-other-target":("",N%"legacy"+"namespace legacy { namespace m { inline int g() { return 0; } } }\nnamespace al = legacy::n;\nint main() { return legacy::n::g(); }\n",N%"acme"+"namespace acme { namespace m { inline int g() { return 0; } } }\nnamespace al = acme::m;\nint main() { return acme::n::g(); }\n",[]),
"x1-split-target":("",G%"legacy"+"namespace legacy { inline int h() { return 0; } }\nnamespace al = legacy;\nint main() { return legacy::g(); }\n",G%"acme"+"namespace legacy { inline int h() { return 0; } }\nnamespace al = acme;\nint main() { return acme::g(); }\n",["kept legacy::h()"]),
"x1-split-target-kept":("",G%"legacy"+"namespace legacy { inline int h() { return 0; } }\nnamespace al = legacy;\nint main() { return legacy::g(); }\n",G%"acme"+"namespace legacy { inline int h() { return 0; } }\nnamespace al = legacy;\nint main() { return acme::g(); }\n",["kept legacy::h()"]),
"y1-dep-opens-root":("namespace legacy { struct Dep { int x; }; }\n",G%"legacy"+"namespace al = legacy;\n"+M,G%"acme"+"namespace al = acme;\n"+M,[]),
"y1-dep-opens-root-used-through-al":("namespace legacy { struct Dep { int x; }; }\n",G%"legacy"+"namespace al = legacy;\nint main() { al::Dep d{0}; return d.x + al::g(); }\n",G%"acme"+"namespace al = acme;\nint main() { legacy::Dep d{0}; return d.x + al::g(); }\n",[]),
"y1-dep-opens-root-alias-of-nested":("namespace legacy { struct Dep { int x; }; }\n",N%"legacy"+"namespace al = legacy::n;\n"+M,N%"acme"+"namespace al = acme::n;\n"+M,[]),
"y1-dep-opens-nested-only":("namespace legacy { namespace n { struct Dep { int x; }; } }\n",N%"legacy"+"namespace al = legacy::n;\n"+M,N%"acme"+"namespace al = acme::n;\n"+M,[]),
"y1-dep-opens-root-empty":("namespace legacy { }\n",G%"legacy"+"namespace al = legacy;\n"+M,G%"acme"+"namespace al = acme;\n"+M,[]),
"y1-block-scope-dep-opens-root":("namespace legacy { struct Dep { int x; }; }\n",G%"legacy"+"int main() { namespace al = legacy; return al::g(); }\n",G%"acme"+"int main() { namespace al = acme; return al::g(); }\n",[]),
"y1-dep-opens-root-directive":("namespace legacy { struct Dep { int x; }; }\n",G%"legacy"+"using namespace legacy;\nint main() { return g(); }\n",G%"acme"+"using namespace acme;\nint main() { return g(); }\n",[]),
"y1-dep-opens-root-directive-pair":("namespace legacy { struct Dep { int x; }; }\n",G%"legacy"+"using namespace legacy;\nint main() { return g(); }\n",G%"acme"+"using namespace legacy;\nusing namespace ::acme;\nint main() { return g(); }\n",[]),
"s2-dep":(DEP,"namespace legacy { namespace al = detail; inline int f() { return al::g(); } }\nint main() { return legacy::f(); }\n","namespace acme { namespace al = ::legacy::detail; inline int f() { return al::g(); } }\nint main() { return acme::f(); }\n",[]),
"s2-dep-file-scope":(DEP,"namespace legacy { inline int f() { return 0; } }\nnamespace al = legacy::detail;\nint main() { return al::g(); }\n","namespace acme { inline int f() { return 0; } }\nnamespace al = legacy::detail;\nint main() { return al::g(); }\n",[]),
"s3-using-enum":("",E%(("legacy",)*3),E%(("acme",)*3),[]),
}
def sh(a): p=subprocess.run([str(x) for x in a],capture_output=True,text=True); return p.returncode,p.stdout+p.stderr
def build(d,exe):
    c,o=sh(["clang++-19","-std=c++20","-fuse-ld=lld",f"-I{d}",*sorted(d.glob("*.cpp")),"-o",exe])
    return "runs="+str(subprocess.run([str(exe)]).returncode) if c==0 else "FAILS "+"; ".join(l for l in o.splitlines() if "error" in l)[:200]
for name,(dep,a,pa,kept) in D.items():
    if len(sys.argv)>3 and not any(name.startswith(x) for x in sys.argv[3:]): continue
    root=out/name
    if root.exists(): shutil.rmtree(root)
    src,post,st=root/"src",root/"post",root/"store"; (src/"dep").mkdir(parents=True); (src/"dep/dep.h").write_text("#pragma once\n"+dep)
    (src/"a.cpp").write_text('#include "dep/dep.h"\n'+a); shutil.copytree(src,post); (post/"a.cpp").write_text('#include "dep/dep.h"\n'+pa)
    cdb=src/"compile_commands.json"; cdb.write_text(json.dumps([{"directory":str(src),"file":str(src/"a.cpp"),"arguments":["/usr/bin/clang++-19","-std=c++20",f"-I{src}","-c",str(src/"a.cpp")]}]))
    print(f"== {name}: before {build(src,root/'pre')}; after {build(post,root/'postx')}")
    own=["--owned",src,"--readonly",src/"dep"]
    c,o=sh([slip,"parse","-j","1","--db",cdb,"--store",st,*own]); plan=next(l[5:].strip() for l in o.splitlines() if l.startswith("plan "))
    (root/"rule.txt").write_text("relocate legacy => :: acme\n"+"\n".join(kept)+"\n")
    c,o=sh([slip,"declare","--plan",plan,"--store",st,"--from",root/"rule.txt","--out",root/"d.decl",*own,"--root",src,"--post",post])
    if c: print("   declare",c,o[-300:])
    c,o=sh([slip,"verify","--round","1","--findings","100","-j","1","--plan",plan,"--store",st,"--declared",root/"d.decl","--root",src,"--post",post,"--report",root/"r.json"])
    r=json.loads((root/"r.json").read_text()) if (root/"r.json").exists() else {}
    print(f"   verify exit {c} {r.get('verdict')}",{k:v for k,v in r.get("observers",{}).items() if v and k not in("plan","selected")})
    for g in r.get("findings",{}).get("groups",[]): print("   finding",g["kind"],"|",g["name"],"| field",g.get("field"),"| cause",g.get("cause"),"|",{k:(v["node"],v["line"],v["what"][:200]) for k,v in (g.get("where") or {}).items()})
    for s in r.get("agreement",{}).get("stale",[]): print("   stale direct",s["direct"],[e["name"] for e in s["entities"]])
    if not r: print(o[-600:])
