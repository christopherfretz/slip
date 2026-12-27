#pragma once
#include "dep/h.h"
namespace legacy {
struct A { char c; };
constexpr int operator|(A, A) { return 1; }
inline int f() { int x = A{} | A{}; return x; }
}
