import re,sys
s=open('$BUILD/710-scratch/readers.py').read(); i=s.index('dep=\'#pragma once'); exec(s[:i]); UN=False
show=lambda s:(sorted(set(re.findall(r'(?:unsupported|unaccounted) [A-Za-z/_-]+|"changed"',json.dumps(s))))[:4],s.get("unread_owned_headers_count"))
O="#pragma once\nnamespace legacy { inline int f(int) { return 1; } }\n"
D='#pragma once\nnamespace legacy { template <class T> int g(T t) { return f(t); } struct S {}; int f(S); }\n'
M={"engine":("--judged-control","--judge-rounds","40"),"ordinary":(),"ladders":("--site-ladders","--judge-rounds","10")}
U='#include "own.h"\n#include "dep.h"\nint main() { return legacy::f(1)%s; }\n'
OUTF='#include "own.h"\n#include "dep.h"\nint main() { return legacy::g(1); }\n'
for m,modes in M.items():
    run("E1 an owned .cpp that no command compiles, "+m,{"s/dep.h":"","s/own.h":O,"s/m.cpp":'#include "own.h"\nint main() { return legacy::f(1); }\n',"s/win.cpp":'#include "own.h"\nint win() { return legacy::f(2); }\n'},[("m.cpp",)],["m.cpp"],modes=modes,show=show)
    run("E2 read-only template that calls a mover, instantiated by nobody in the run, "+m,{"s/dep.h":D,"s/own.h":O,"s/m.cpp":U%"","s/out.cpp":OUTF},[("m.cpp",)],["out.cpp"],modes=modes,extra=("--unobserved","s/out.cpp"),show=show)
    run("E3 the same, instantiated in the run, "+m,{"s/dep.h":D,"s/own.h":O,"s/m.cpp":U%"+legacy::g(1)"},[("m.cpp",)],["m.cpp"],modes=modes,show=show)
    run("E4 the header with the owned template no unit reads, "+m,{"s/dep.h":"","s/own.h":O,"s/m.cpp":'#include "own.h"\nint main() { return legacy::f(1); }\n',"s/never.h":'#pragma once\n#include "own.h"\nnamespace legacy { inline int h() { return f(1); } }\n'},[("m.cpp",)],["m.cpp"],modes=modes,show=show)
