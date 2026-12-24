#pragma once
#include "dep/dep.h"
namespace acme { template <class T> int f(T& t); int f(::legacy::S&); }
namespace legacy { class S { friend int (::acme::f)(S&); int v = 7; public: S() {}  }; }
namespace acme { template <class T> int f(T& t) { return requires { t.v; } ? 2 : 1; } }
