#pragma once
#include "dep/dep.h"
namespace acme { template <class T> int f(::legacy::S<T>& t); }
namespace legacy { template <class T> class S { friend int (::acme::f)(S<T>&); int v = 7; public: S() {} }; }
namespace acme { template <class T> int f(::legacy::S<T>& t) { return requires { t.v; } ? 2 : 1; } }
