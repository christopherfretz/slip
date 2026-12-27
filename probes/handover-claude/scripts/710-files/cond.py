#!/usr/bin/env python3
"""cond.py SLIP WORK [std..]: which condition makes the engine reject a reader that carries ownership/skipped-group-reads-owned-macro"""
import re,sys
s=open('$BUILD/710-scratch/readers.py').read(); i=s.index('dep=\'#pragma once'); exec(s[:i]); UN=False
STDS=sys.argv[3:] or ["c++17","c++23"]
db0=db
OWN="#pragma once\nnamespace legacy { inline int moved() { return 3; } }\n"
MAIN='#include "own.h"\nint other();\nint main() { return legacy::moved() + other(); }\n'
G={ # body of the header with the group
 "skipped, flag defined":  ("#define OWN_FLAG 1\n",'#ifndef OWN_FLAG\n#include <cstddef>\n#endif\n'),
 "skipped, flag undefined by owned code": ("#define OWN_FLAG 1\n#undef OWN_FLAG\n",'#ifdef OWN_FLAG\n#include <cstddef>\n#endif\n'),
 "skipped, plain undefined": ("",'#ifdef OWN_FLAG\n#include <cstddef>\n#endif\n'),
 "taken, computed include": ("#define HAVE_B 1\n#define B_HDR <cstddef>\n",'#ifdef HAVE_B\n#include B_HDR\n#endif\n'),
 "skipped, computed include": ("#define NO_B 1\n#define B_HDR <cstddef>\n",'#ifndef NO_B\n#include B_HDR\n#endif\n'),
}
R={"reader has a mover":('#include "own.h"\nint other() { return legacy::moved() + dep::z(); }\n'),"reader has no mover":'int other() { return 3 + dep::z(); }\n'}
def causes(s,k,r):
    c=[(x.get("place") or {}).get("line") for x in s.get("carried_pending") or []]
    t=json.dumps(s); 
    return f"carried at line {c} | reader verdicts {sorted(set(re.findall(r'(?:unsupported|unaccounted) [A-Za-z/_-]+',t)))}"
for std in STDS:
  def db(r,us,name="cdb.json"):
    db0(r,us,name); p=r/name; p.write_text(p.read_text().replace("-std=c++20","-std="+std))
  for g_,(defs,body) in G.items():
    for w,rd in R.items():
      for hdr in ("read-only","owned"):
        for m,modes in (("engine",("--judged-control","--judge-rounds","40")),("ordinary",()),("ladders",("--site-ladders","--judge-rounds","10"))):
          h="dep.h" if hdr=="read-only" else "mine.h"
          fs={"s/dep.h":"#pragma once\n","s/own.h":OWN,"s/m.cpp":MAIN,"s/b.cpp":defs+f'#include "{h}"\n'+rd}
          fs["s/"+h]="#pragma once\n"+body+"namespace dep { inline int z() { return 1; } }\n"
          run(f"{std} {g_}, {w}, header {hdr}, {m}",fs,[("m.cpp",),("b.cpp",)],["m.cpp","b.cpp"],modes=modes,show=lambda s:causes(s,0,0))
