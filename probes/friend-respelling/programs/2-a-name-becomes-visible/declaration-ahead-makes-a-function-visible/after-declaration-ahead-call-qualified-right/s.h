#pragma once
#include "dep/dep.h"
inline int f(long) { return 1; }
namespace acme { int f(int); }
namespace legacy { class S { friend int (::acme::f)(int); int v = 7; public: S() {}  }; }
namespace acme { inline int use() { return ::f(1); } inline int f(int) { return 2; } }
