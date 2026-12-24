#pragma once
#include "dep/dep.h"
struct Any { template <class T> Any(T&) {} };
inline int f(Any) { return 1; }
namespace acme { int f(::legacy::S&, int); }
namespace legacy { class S { friend int (::acme::f)(S&, int); int v = 7; public: S() {}  }; }
namespace acme { inline int use(::legacy::S& s) { return ::f(s); } inline int f(::legacy::S& s, int = 3) { return 2; } }
