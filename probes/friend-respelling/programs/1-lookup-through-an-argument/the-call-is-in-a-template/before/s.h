#pragma once
#include "dep/dep.h"
namespace lib { template <class T> int f(const T&) { return 1; } template <class T> int call(const T& t) { return f(t); } }
namespace legacy { class S { friend int f(const S&); int v = 7; public: S() {}  }; }
namespace legacy { inline int f(const S&) { return 2; } }
