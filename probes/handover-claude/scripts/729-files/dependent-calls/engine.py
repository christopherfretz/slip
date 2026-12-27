# a dependent call in owned code whose function stays in a dependency
import sys,pathlib
sys.path.insert(0,str(__import__('pathlib').Path(__file__).resolve().parent)); import run
run.W=pathlib.Path(__file__).resolve().parent/'w'; run.W.mkdir(exist_ok=True); run.SLIP=sys.argv[1]
DEP='#pragma once\nnamespace legacy {\ntemplate <class T> int cf(const T &t) { return t.v; }\n}\n'
def go(n,body,main):
    H='#pragma once\n#include "../dep/dep.h"\nnamespace legacy {\nstruct Item { int v = 14; };\n'+body+'}\n'
    run.case(n,{'dep/dep.h':DEP,'own/op.h':H,'own/main.cpp':'#include "op.h"\nint main() { '+main+' }\n'},{'SLIP_TA_STAY_FIRST':'1','SLIP_TA_ONE_TEXT':'1'})
go('lambda','inline int use() { return [](auto x) { return cf(x); }(Item()); }\n','return legacy::use();')
go('template','template <class T> int use(T x) { return cf(x); }\n','return legacy::use(legacy::Item());')
go('fixed','template <class T> int use(T x) { return cf<T>(x); }\n','return legacy::use(legacy::Item());')
go('plain','inline int use(Item x) { return cf(x); }\n','return legacy::use(legacy::Item());')
