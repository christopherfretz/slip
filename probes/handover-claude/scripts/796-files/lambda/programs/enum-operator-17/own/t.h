#pragma once
#include "dep/h.h"
namespace legacy {
enum K : unsigned { k1 = 1, k2 = 0 };
inline int f() { unsigned x = k1 | k2; return (int)x; }
}
