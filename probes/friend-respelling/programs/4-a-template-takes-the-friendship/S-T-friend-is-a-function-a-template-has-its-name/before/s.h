#pragma once
#include "dep/dep.h"
namespace legacy { template <class T> int f(S<T>& t); }
namespace legacy { template <class T> class S { friend int f(S<T>&); int v = 7; public: S() {} }; }
namespace legacy { template <class T> int f(S<T>& t) { return requires { t.v; } ? 2 : 1; } }
