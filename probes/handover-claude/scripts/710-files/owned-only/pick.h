#pragma once
#include <cassert>
inline int z() { int n = 1; assert(n++); return n == 2 ? 1 : 90; }
