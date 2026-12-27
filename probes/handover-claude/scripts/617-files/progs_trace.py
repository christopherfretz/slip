"""TRACE: what ordinary mode and the site ladders publish when a unit has only indeterminate findings. Every wrong image: `Dep` names mason::Dep after the move."""
from progs_main import INFO,GEN,MAIN,DEP
P={}
def add(n,pre,body,std='c++26',rig=None,**k):
    P[n]=dict(f={'m.cpp':'#include "dep.h"\n'+pre+'namespace @N@ { int h() { '+body+' } }\nint g() { return @N@::h(); }\n'+MAIN},ro={'dep.h':DEP},std={'m.cpp':std},right=[('m.cpp',rig or 'Dep()','::'+(rig or 'Dep()'))],wrong={'captured':[('m.cpp','::'+(rig or 'Dep()'),rig or 'Dep()')]},**k)
add('t0-control-plain','','return Dep().k();','c++23')
# the wrong name is an ORDINARY name; the only reflection of the unit names int
add('t1-reflection-beside-ordinary-name',INFO,'constexpr auto r = ^^int; return Dep().k();')
add('t2-splice-beside-ordinary-name',INFO,'typename [:^^int:] z = 0; return Dep().k() + z;')
# no reflection at all: other forms verify cannot write
add('t3-vla','','int n = 2; int a[n]; a[0] = 0; return Dep().k() + a[0];','c++23')
add('t4-vla-c++17','','int n = 2; int a[n]; a[0] = 0; return Dep().k() + a[0];','c++17')
add('t5-elaborated-only-class','','struct Nowhere *p = 0; return Dep().k() + (p != 0);','c++23')
# the indeterminate finding is in ANOTHER unit of the same file: h() itself is complete, so its change is seen
add('t6-reflection-in-another-unit',INFO+'int other() { constexpr auto r = ^^int; return 0; }\n','return Dep().k();')
