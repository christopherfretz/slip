#pragma once
#include "o.h"
namespace legacy {
template <class T> auto fn(T t) { int s = 0; for (int x : t) s += x; return s; }
template <class T> int plain(T t) { int s = 0; for (int x : t) s += x; return s; }
template <class T> struct C { auto run(T t) { int s = 0; for (int x : t) s += x; return s; } };
inline auto lam = [](auto t) { int s = 0; for (int x : t) s += x; return s; };
inline bool operator!=(other::It a, other::It b) { return a.p != b.p; }
}
