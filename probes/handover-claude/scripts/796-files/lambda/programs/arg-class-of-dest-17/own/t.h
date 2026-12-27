#pragma once
#include "dep/h.h"
namespace legacy {
struct A { char c; };
constexpr int pick(acme::S, long) { return 1; }
inline int f() { int x = pick(acme::S{}, 1); return x; }
}
