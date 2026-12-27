#pragma once
#include <utility>
namespace legacy {
struct Arg { int v; };
inline int swaps = 0;
inline void swap(Arg &a, Arg &b) { int t = a.v; a.v = b.v; b.v = t; ++swaps; }
inline int beside() { return 3; }
}
