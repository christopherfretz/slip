#pragma once
#include "dep/dep.h"
namespace legacy { template <class T> int f(T& t); }
namespace legacy { class S { friend int f(S&); int v = 7; public: S() {}  }; }
namespace legacy { template <class T> int f(T& t) { return requires { t.v; } ? 2 : 1; } }
