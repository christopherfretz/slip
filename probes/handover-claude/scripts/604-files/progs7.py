P={}
def T(n,pol,main,**x): 
    f={'m.cpp':main}; f.update({k.replace('_','.'):v for k,v in x.items()})
    f['zz.cpp']='int zz;\n'+('' if 'main(' in ''.join(f.values()) else 'int main() { return 0; }\n')
    P[n]=(pol.replace('legacy','llvm'),{k:v.replace('legacy','llvm').replace('acme','mason') for k,v in f.items()})
d='#define D1 int x1; int y1;\n#define D2 int x2; int y2;\n'; sp='namespace legacy { int spare; }\n'; p12='stay legacy::x1\nstay legacy::x2\n'
a,b='namespace legacy { D1 struct T','namespace legacy { D2 struct T'
T('u1_one',p12,d+b+' {}; }\n'+a+'; }\n'+sp)
T('u3_own',p12,d+a+'; }\n'+b+' {}; }\n'+sp)
T('u3_none',p12,d+a+' {}; }\n'+b+'; }\n'+sp)
T('u3_ref',p12,d+a+' {}; }\n'+b+'; }\n'+sp+'legacy::T *p;\n')
T('u3_both',p12,d+a+'; }\nlegacy::T *p;\n'+b+' {}; }\n'+sp)
T('u2_second','stay legacy::x1\n','#define D1 int x1; int y1;\nnamespace legacy { D1 extern int x; }\n#pragma GCC poison acme\nnamespace legacy { int x; }\nint *k = &legacy::x;\n',b_cpp=sp)
T('u4_refused',p12+'stay legacy::x\n',d+'namespace legacy { D1 extern int y; }\nnamespace legacy { D2 extern int y; }\nnamespace legacy { int x, y; }\n',b_cpp=sp)
T('w476_bank','stay legacy::x\n','namespace legacy { int x,y; }\nnamespace legacy { int spare; }\n')
T('w495_refusal','stay legacy::x\n','namespace legacy{int x,y;} namespace legacy{int z;}\n')
T('w495_partial','stay legacy::x\n','namespace legacy{extern int x,y;} namespace legacy{int y;} namespace legacy{int z;}\n')
T('w502_tied','stay legacy::x\n','namespace legacy{extern int x,y;} namespace legacy{int y,z;} namespace legacy{int spare;}\n')
H="namespace legacy{extern int x,y,w;} namespace legacy{inline int y; inline int w;} namespace legacy{inline int z;}\n"
T('w502_both','stay legacy::x\n','#include "api.h"\n',api_h='#pragma once\n'+H,b_cpp='#include "api.h"\n')
W=r"""#ifdef A6_SCOPE
#define WRAP namespace hidden {
WRAP
#undef WRAP
#define WRAP }
WRAP
#endif
namespace legacy {
inline int move() { return 1; }
#if 1
inline int together() { return 4; }
inline int guarded() { return 5; }
#endif
inline int later_hold() { return 6; }
namespace {
int stay() { return 2; }
int other() { return 3; }
}
}
"""
c=lambda n:'#include "placement.h"\nint %s() { return legacy::move() + legacy::stay() + legacy::other(); }\n'%n
T('w476_anon','stay legacy::(anonymous namespace)::stay()\nstay legacy::guarded()\nstay legacy::later_hold()\n',c('first'),b_cpp=c('second'),placement_h=W)
X=r"""namespace legacy { template<class T> struct A {}; }
namespace legacy { template<class T> struct A<T*> {}; }
namespace legacy {
#ifndef SECOND
template<> struct A<int*> {};
#else
inline int next() { return 3; }
#endif
}
namespace legacy { inline int spare() { return 42; } }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
inline int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
"""
T('w495_cross','stay legacy::A\nstay legacy::pick\n','#include "t.h"\n#define DISCARD_PASTE(...)\n#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))\nint main() { return XX(legacy::A<char>); }\n',t_h=X,b_cpp='#define SECOND\n#include "t.h"\nint ok() { return legacy::spare(); }\nint use() { return legacy::next(); }\n')
