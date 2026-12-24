#pragma once
#include "dep/dep.h"
namespace lib { template <class T> int f(const T&) { return 1; } template <class T> int call(const T& t) { return f(t); } }
namespace acme { int f(const ::legacy::S&); }
namespace legacy { class S { friend int (::acme::f)(const S&); int v = 7; public: S() {}  }; }
namespace legacy { using ::acme::f; }
namespace acme { inline int f(const ::legacy::S&) { return 2; } }
