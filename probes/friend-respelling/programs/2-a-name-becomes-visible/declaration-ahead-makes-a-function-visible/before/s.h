#pragma once
#include "dep/dep.h"
inline int f(long) { return 1; }
namespace legacy { class S { friend int f(int); int v = 7; public: S() {}  }; }
namespace legacy { inline int use() { return f(1); } inline int f(int) { return 2; } }
