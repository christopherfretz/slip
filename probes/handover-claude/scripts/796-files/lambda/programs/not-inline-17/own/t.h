#pragma once
#include "dep/h.h"
namespace legacy {
struct A { char c; };
constexpr int pick(A, long) { return 1; }
int f();

}
