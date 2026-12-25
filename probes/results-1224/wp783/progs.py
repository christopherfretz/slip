T='''#pragma once
namespace acme { namespace bits { template <class E> struct is_b { static constexpr bool v = false; };
template <class E, bool = is_b<E>::v> struct en {}; template <class E> struct en<E, true> { using t = E; };
template <class E, class T = typename en<E>::t> E operator|(E a, E b) { return static_cast<E>(int(a) | int(b)); }
template <class E, class T = typename en<E>::t> E operator&(E a, E b) { return static_cast<E>(int(a) & int(b)); } } }
'''
MAC='#define ENABLE_BITS() using ::acme::bits::operator|; using ::acme::bits::operator&\n'
P='#pragma once\n#include "dep/d.h"\n'
C='''#include "own/l.h"
namespace legacy { enum class F { A = 1, B = 2, C = 4 }; int use(F f) { return int(f); } }
template <> struct acme::bits::is_b<legacy::F> { static constexpr bool v = true; };
namespace legacy { int go() { return use(F::A | F::B | F::C); } }
int main() { return legacy::go(); }
'''
CN=C.replace('namespace legacy {','namespace legacy { namespace N {').replace(' }\n',' } }\n').replace('legacy::F','legacy::N::F').replace('return legacy::go(); } }','return legacy::N::go(); }').replace('static constexpr bool v = true; } }','static constexpr bool v = true; }')
# forms 1, 2
S['f1-empty']={'dep/d.h':T+MAC,'own/l.h':P+'namespace legacy { ENABLE_BITS(); }\n','own/a.cpp':C}
S['f1-full']={'dep/d.h':T+MAC+'namespace acme { ENABLE_BITS(); }\n','own/l.h':P+'namespace legacy { ENABLE_BITS(); }\n','own/a.cpp':C}
S['f1-both-hdr']={'dep/d.h':T+MAC+'namespace acme { ENABLE_BITS(); }\n','own/l.h':P+'namespace legacy { ENABLE_BITS(); inline int extra() { return 0; } }\n','own/a.cpp':C}
S['f2-empty']={'dep/d.h':T+MAC,'own/l.h':P+'namespace legacy { namespace N { ENABLE_BITS(); } }\n','own/a.cpp':CN}
S['f2-rootfull']={'dep/d.h':T+MAC+'namespace acme { ENABLE_BITS(); }\n','own/l.h':P+'namespace legacy { namespace N { ENABLE_BITS(); } }\n','own/a.cpp':CN}
S['f2-destN']={'dep/d.h':T+MAC+'namespace acme { ENABLE_BITS(); namespace N { int dn(); } }\n','own/l.h':P+'namespace legacy { namespace N { ENABLE_BITS(); } }\n','own/a.cpp':CN}
S['f2-full']={'dep/d.h':T+MAC+'namespace acme { ENABLE_BITS(); namespace N { ENABLE_BITS(); } }\n','own/l.h':P+'namespace legacy { namespace N { ENABLE_BITS(); } }\n','own/a.cpp':CN}
# overload written functions through the macro
FN='#pragma once\nnamespace acme { namespace bits { inline int f(long) { return 1; } } %s }\n#define ENABLE_F() using ::acme::bits::f\n'
S['fn-plain']={'dep/d.h':FN%'','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
S['fn-dup']={'dep/d.h':FN%''+'namespace acme { ENABLE_F(); }\n','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
# wrong twins: destination overload that a call then selects
S['tw-dest-overload']={'dep/d.h':FN%'inline int f(int) { return 2; }','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
S['tw-dest-using-overload']={'dep/d.h':'#pragma once\nnamespace acme { namespace bits { inline int f(long) { return 1; } } namespace more { inline int f(int) { return 2; } } using more::f; }\n#define ENABLE_F() using ::acme::bits::f\n','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
# later overload in the destination, after the header
S['tw-later-overload']={'dep/d.h':FN%'','dep/e.h':'#pragma once\nnamespace acme { inline int f(int) { return 2; } }\n','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\n#include "dep/e.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
# a later overload in bits: declared before / after the using
S['tw-order']={'dep/d.h':FN%'','dep/e.h':'#pragma once\nnamespace acme { namespace bits { inline int f(int) { return 2; } } ENABLE_F(); }\n','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\n#include "dep/e.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
# dependency caller in acme: moved using adds a candidate to a dependency's own call written later
S['tw-dep-caller']={'dep/d.h':'#pragma once\nnamespace acme { namespace bits { inline int f(int) { return 2; } } inline int f(long) { return 1; } }\n#define ENABLE_F() using ::acme::bits::f\n','dep/e.h':'#pragma once\nnamespace acme { inline int depgo() { return f(1); } }\n','own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\n#include "dep/e.h"\nint main() { return acme::depgo(); }\n'}
# relative body
RB='#pragma once\nnamespace acme { namespace bits { inline int f(int) { return 2; } } }\nnamespace bits { inline int f(int) { return 1; } }\n#define ENABLE_F() using bits::f\n'
S['tw-relative']={'dep/d.h':RB,'own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
S['relative-same']={'dep/d.h':RB.replace('namespace acme { namespace bits { inline int f(int) { return 2; } } }\n',''),'own/l.h':P+'namespace legacy { ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
RO='#pragma once\nnamespace acme { namespace bits { inline int f(int) { return 2; } } }\n#define ENABLE_F() using bits::f\n'
S['tw-relative-own']={'dep/d.h':RO,'own/l.h':P+'namespace legacy { namespace bits { inline int f(int) { return 1; } } ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1); } }\nint main() { return legacy::go(); }\n'}
S['tw-relative-own2']={'dep/d.h':RO.replace('f(int)','f(long)'),'own/l.h':P+'namespace legacy { namespace bits { inline int f(int) { return 1; } } ENABLE_F(); }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { int go() { return f(1L); } }\nint main() { return legacy::go(); }\n'}
# nested merge captures
S['tw-nested-ambig']={'dep/d.h':'#pragma once\nnamespace acme { namespace bits { inline int f(long) { return 1; } } namespace N { inline int f(unsigned) { return 2; } } }\n#define ENABLE_F() using ::acme::bits::f\n','own/l.h':P+'namespace legacy { namespace N { ENABLE_F(); } }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { namespace N { int go() { return f(1); } } }\nint main() { return legacy::N::go(); }\n'}
S['tw-nested-capture']={'dep/d.h':'#pragma once\nnamespace acme { namespace bits { inline int f(long) { return 1; } } namespace N { inline int f(int) { return 2; } } }\n#define ENABLE_F() using ::acme::bits::f\n','own/l.h':P+'namespace legacy { namespace N { ENABLE_F(); } }\n','own/a.cpp':'#include "own/l.h"\nnamespace legacy { namespace N { int go() { return f(1); } } }\nint main() { return legacy::N::go(); }\n'}
