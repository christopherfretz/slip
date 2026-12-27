#pragma once
#include "kit.h"
namespace legacy {
struct Arg { int v; };
struct Other { int v; operator Arg() const { return Arg{v}; } };
inline int score(const Arg &a) { return a.v; }
inline int score(...) { return 9; }
inline int beside() { return 3; }
}
