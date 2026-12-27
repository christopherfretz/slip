#include "shared.h"
namespace a { int f(); int f(int); int v; struct S { int m; int g(); static int s; template<class T> struct In {}; }; enum class E { e1, e2 }; template<class T> T tf(T); }
namespace b { int x; }
using a::f;
using a::v;
using namespace b;
namespace al = a;
namespace al2 = al;
using enum a::E;
int a::S::g() { return m; }
int a::S::s = 0;
int al::f() { return 0; }
