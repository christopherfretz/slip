#!/usr/bin/env python3
"""run.py --work DIR --std LIST --modes LIST [--only SUB] NAME=SLIP...   one line per run; clang++-19 and g++-14 values"""
import argparse, json, os, pathlib, shutil, subprocess
from concurrent.futures import ThreadPoolExecutor
OWN_H="#pragma once\nnamespace legacy { int size(int v); }\n"
OWN_CPP='#include "own/own.h"\nint legacy::size(int v) { return v + 3; }\n'
MAIN='#include "own/own.h"\n#include "dep/dep.h"\nint main() { return dep::call() + legacy::size(0); }\n'
MAINS=MAIN.replace('"dep/dep.h"','<dep.h>')
DEP='namespace legacy { inline int size(long v) { return v + 40; } }\nint dep::call() { return legacy::size(1); }\n'
DEPQ='#include "dep/dep.h"\n'+DEP; DEPS='#include <dep.h>\n'+DEP
CALL="namespace dep { int call(); }\n"
def g(inc,mac="DEP_USES_OWN"): return f"#if {mac}\n{inc}\n#endif\n"
ON=["-DDEP_USES_OWN=1"]; OFF=["-DDEP_USES_OWN=0"]
def lib(skipped,dep=DEPQ,**f):
    return {"code/m.cpp":MAIN,"dep/dep.h":"#pragma once\n"+skipped+CALL,"dep/dep.cpp":dep}
GCC={"sys/usr/lib/gcc/x86_64-linux-gnu/14/crtbegin.o":""}
def sysd(d,skipped): return {"code/m.cpp":MAINS,f"{d}/dep.h":"#pragma once\n"+skipped+CALL,"dep/dep.cpp":DEPS,**GCC}
EMB=lambda x:{"code/m.cpp":MAIN,"dep/dep.h":"#pragma once\ninline int emb() {\n#if DEP_USES_OWN\nstatic const unsigned char s[] = {\n#embed "+x+"\n};\nreturn sizeof(s);\n#else\nreturn 1;\n#endif\n}\n"+CALL,"dep/dep.cpp":'#include "dep/dep.h"\nint dep::call() { return emb(); }\n'}
HOOK='#pragma once\n#if HOOK_MORE\n#include "own/own.h"\n#endif\n'
SYS=["--sysroot=@/sys","--target=x86_64-linux-gnu"]
INLINE='#include "own/own.h"\n#include "dep/dep.h"\nint main() { return dep::twice(legacy::size(1)); }\n'
# name: files, run flags, library flags, extra dict
C={}
def case(n,files,run=[],libf=ON,**k): C[n]=dict(files=files,run=run,lib=libf,**k)
D0=["-I@/code","-I@"]
NAME=g('#include <own.h>'); QNAME=g('#include "own.h"')
COPY="#pragma once\nnamespace legacy { int size(int v); }\nnamespace dep { int unused_copy(); }\n"
# A1 no command names code/own
case("A1 directory of no command, quoted",lib(QNAME),ldirs=["-I@/code/own"]+D0)
case("A1 directory of no command, angled",lib(NAME),ldirs=["-I@/code/own"]+D0)
case("A1 embed-dir of no command",EMB("<own.h>"),libf=ON+["--embed-dir=@/code/own"],clang_only=True)
# A2 only the order differs: the run finds the library's cfg.h (without the overload), the library's build the owned one
case("A2 order, found read-only",{**lib(g("#include <cfg.h>")),"dep/inc/cfg.h":"#pragma once\n","code/inc/cfg.h":'#pragma once\n#include "own/own.h"\n'},dirs=["-I@/dep/inc","-I@/code/inc"]+D0,ldirs=["-I@/code/inc","-I@/dep/inc"]+D0)
# A3 the directory is there as -iquote; the library names it with -I
case("A3 iquote in the run",lib(NAME),dirs=["-iquote","@/code/own"]+D0,ldirs=["-I@/code/own"]+D0)
# A4 -idirafter in the run, behind the system's file of that name
case("A4 idirafter in the run",{**lib(g("#include <assert.h>")),"code/late/assert.h":'#pragma once\n#include "own/own.h"\n'},dirs=D0+["-idirafter","@/code/late"],ldirs=["-I@/code/late"]+D0)
# A5 the holder is reached through another directory of the database: the quoted name is looked up beside another spelling
case("A5 beside another spelling of the holder",{**lib(""),"code/m.cpp":MAIN.replace('"dep/dep.h"','<kit/dep.h>'),"dep/real/kit/dep.h":"#pragma once\n"+g('#include "cfg.h"')+CALL,"dep/alt/kit/dep.h":"-> ../../real/kit/dep.h","dep/alt/kit/cfg.h":"-> ../../../code/own/own.h","dep/dep.cpp":DEPQ.replace('"dep/dep.h"','<kit/dep.h>')},dirs=["-I@/dep/real","-I@/dep/alt"]+D0,ldirs=["-I@/dep/alt","-I@/dep/real"]+D0)
# A6 a linked directory, in a directory that only another command of the run names
case("A6 link, directory of another command",{**lib(g("#include <api/own.h>")),"dep/alt/api":"-> ../../code/own"},own=["-I@/dep/alt"],ldirs=["-I@/dep/alt"]+D0)
case("A6 link, directory of no command",{**lib(g("#include <api/own.h>")),"dep/alt/api":"-> ../../code/own"},ldirs=["-I@/dep/alt"]+D0)
# A7 include_next: the owned directory comes before the holder's in the run and after it in the library's build
nx={"code/m.cpp":MAIN.replace('"dep/dep.h"','<dep.h>'),"dep/inc/dep.h":"#pragma once\n"+g("#include_next <own.h>")+CALL,"dep/dep.cpp":DEPS}
case("A7 include_next, order",nx,dirs=["-I@/code/own","-I@/dep/inc"]+D0,ldirs=["-I@/dep/inc","-I@/code/own"]+D0)
# A8 two commands have one directory each
case("A8 directory of another command",lib(NAME),own=["-I@/code/own"],ldirs=["-I@/code/own"]+D0)
# A10 the library's build is in the database and the run cannot read it
case("A10 left out of the run",lib(NAME),libf=ON+["-I@/code/own"],refused=True)
# A11 the same as A2 with an include that no group skips (not this rule's subject)
case("A11 order, include not skipped",{**lib("#include <cfg.h>\n"),"dep/inc/cfg.h":"#pragma once\n","code/inc/cfg.h":'#pragma once\n#include "own/own.h"\n'},dirs=["-I@/dep/inc","-I@/code/inc"]+D0,ldirs=["-I@/code/inc","-I@/dep/inc"]+D0)
MODES={"engine":["--judged-control","--judge-rounds","40"],"ordinary":[],"ladders":["--site-ladders","--judge-rounds","10"]}
def sh(a,cwd,**e): return subprocess.run([str(x) for x in a],cwd=cwd,capture_output=True,text=True,env={**os.environ,**e})
def value(cc,std,units,src,out):
    objs=[]
    for n,fl in units:
        o=out.with_name(out.name+"-"+pathlib.Path(n).stem+".o")
        r=sh([cc,"-w",f"-std={std}",*fl,"-c",src/n,"-o",o],src)
        if r.returncode: return "no build ("+next((l.split("error: ")[-1] for l in r.stderr.splitlines() if "error" in l),r.stderr[-80:])+")"
        objs.append(o)
    r=sh([cc,*objs,"-o",out],src)
    return str(sh([out],src).returncode) if not r.returncode else "no link"
def one(work,label,binary,name,c,std,mode,closed):
    root=work/"".join(x if x.isalnum() else "_" for x in "-".join([label,name,std,mode,str(closed)]))
    if root.exists(): shutil.rmtree(root)
    src=root/"src"; at=lambda f:[x.replace("@",str(src)) for x in f]
    for p,t in {"code/own/own.h":OWN_H,"code/own/own.cpp":OWN_CPP,**c["files"]}.items():
        q=src/p; q.parent.mkdir(parents=True,exist_ok=True)
        if t.startswith("-> "): q.symlink_to(t[3:])
        else: q.write_text(t.replace("@",str(src)))
    run=at(c.get("dirs",D0)+c["run"]); units=[("code/m.cpp",run),("code/own/own.cpp",at(c.get("own",[]))+run)]
    units.append(("dep/dep.cpp",at(c.get("ldirs",D0)+c["lib"])))
    vals=units
    if c.get("nosys"):  # the compilers use their own system directories; only the header comes from the tree
        d=[p for p in c["files"] if p.startswith("sys/") and p.endswith("dep.h")][0].rsplit("/",1)[0]
        vals=[(n,([f for f in fl if not f.startswith(("--sysroot","--target"))]+["-idirafter",f"{src}/{d}"]) if n.startswith("code") else fl) for n,fl in units]
    db=[u for u in units if c.get("listed") or c.get("refused") or not u[0].startswith("dep/")]+([("code/none.cpp",run)] if c.get("missing") else [])
    (root/"cdb.json").write_text(json.dumps([{"directory":str(src),"file":str(src/n),"arguments":[os.environ.get("WORD","clang++-19"),f"-std={std}",*f,*(["-imacros","/dev/null"] if c.get("refused") and n.startswith("dep/") else []),"-c",str(src/n)]} for n,f in db]))
    ccs=["clang++-19"]+([] if c.get("clang_only") else ["g++-14"])
    before=[value(cc,std,vals,src,root/("b"+cc)) for cc in ccs]
    r=sh([binary,"migrate","run","--from","legacy","--to","acme","-j","1",*MODES[mode],*(["--closed-world"] if closed else []),"--db","cdb.json","--owned",src/"code","--readonly",src/"dep",*sum((["--rebuilt",str(src/x)] for x in c.get("rebuilt",[])),[]),"--store","store","--summary","s.json","--relative-to",src,"--patch","patch","--vfs","vfs.json"],root,SLIP_HARNESS="1")
    s=json.loads((root/"s.json").read_text()) if (root/"s.json").exists() else {}
    (root/"out.txt").write_text(r.stdout+r.stderr)
    text=(root/"patch").read_text() if (root/"patch").exists() else ""
    if not s: after=["slip failed "+r.stderr[-200:]]
    elif not text.strip(): after=["nothing published"]
    else:
        post=root/"post"; shutil.copytree(src,post,symlinks=True)
        for d in json.loads((root/"vfs.json").read_text())["roots"]:
            for f in d["contents"]: shutil.copyfile(f["external-contents"],post/pathlib.Path(d["name"]).relative_to(src)/f["name"])
        for p in post.rglob("*.h"):
            if not p.is_symlink() and str(src) in p.read_text(): p.write_text(p.read_text().replace(str(src),str(post)))
        pv=[(n,[x.replace(str(src),str(post)) for x in fl]) for n,fl in vals]
        after=[value(cc,std,pv,post,root/("a"+cc)) for cc in ccs]
    g=[x["publication"] for x in s.get("rounds",[]) if x.get("publication")]; k=s.get("skipped_includes") or {}
    rows=";".join(f"{pathlib.Path(x['file']).name}:{x['line']} {x['written']}={pathlib.Path(x['target'] or '-').name}[{x['answer']}]" for x in k.get("named",[]))
    shutil.rmtree(root/"store",ignore_errors=True)
    return f"{label} | {name} | {std} | {mode} | {'closed' if closed else 'open'} | {'/'.join(before)} -> {'/'.join(after)} | unv {g[-1].get('unverified') if g else None} | {s.get('stop_reason')} | {rows or '-'} | unread {','.join(pathlib.Path(x).name for x in k.get('unread_files',[])[:4]) or '-'}"
a=argparse.ArgumentParser(); a.add_argument("--work",required=True,type=pathlib.Path); a.add_argument("--std",default="c++20"); a.add_argument("--modes",default="engine,ordinary,ladders"); a.add_argument("--only",default=""); a.add_argument("--worlds",default="open,closed"); a.add_argument("-j",type=int,default=5); a.add_argument("slip",nargs="+")
a=a.parse_args(); jobs=[(a.work,*x.split("=",1),n,c,s,m,w=="closed") for x in a.slip for n,c in C.items() if any(o in n for o in a.only.split(",")) for s in a.std.split(",") for m in a.modes.split(",") for w in a.worlds.split(",")]
with ThreadPoolExecutor(a.j) as ex:
    for l in ex.map(lambda j:one(*j),jobs): print(l,flush=True)
