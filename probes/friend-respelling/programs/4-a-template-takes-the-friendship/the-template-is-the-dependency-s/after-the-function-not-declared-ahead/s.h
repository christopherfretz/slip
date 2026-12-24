#pragma once
#include "dep/dep.h"
namespace legacy { class S { friend int (::acme::f)(S&); int v = 7; public: S() {}  }; }
namespace acme { inline int f(::legacy::S& s) { return 7; } }
