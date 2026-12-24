#pragma once
#include "dep/dep.h"
template <class T> int f(const T&) { return 1; }
namespace legacy { class S { friend int f(const S&); int v = 7; public: S() {}  }; }
namespace legacy { inline int f(const S&) { return 2; } }
