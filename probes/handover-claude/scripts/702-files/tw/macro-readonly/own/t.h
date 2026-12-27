#pragma once
#include "k.h"
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
inline int beside() { return 3; }
}
