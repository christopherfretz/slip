#pragma once
namespace legacy { class S; }
namespace acme { template <class T> int f(T& t) { return requires { t.v; } ? 2 : 1; } }
