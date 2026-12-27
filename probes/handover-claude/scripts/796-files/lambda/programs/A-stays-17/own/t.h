#pragma once
#include "dep/h.h"
#include "dep/l.h"
namespace legacy {
constexpr int pick(A, long) { return 1; }
inline int f() { int x = pick(A{}, 1); return x; }
}
