#pragma once
#include "dep/dep.h"
namespace legacy { class S { friend int f(S&); int v = 7; public: S() {}  }; }
namespace legacy { inline int f(S& s) { return s.v; } }
