#pragma once
#include "dep/dep.h"
struct Any { template <class T> Any(T&) {} };
inline int f(Any) { return 1; }
namespace legacy { class S { friend int f(S&, int); int v = 7; public: S() {}  }; }
namespace legacy { inline int use(S& s) { return f(s); } inline int f(S& s, int = 3) { return 2; } }
