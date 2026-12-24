#pragma once
#include "dep/dep.h"
namespace acme { int f(::legacy::S&); }
namespace legacy { class S { friend int (::acme::f)(S&); int v = 7; public: S() {}  }; }
namespace acme { inline int f(::legacy::S& s) { return s.v; } }
