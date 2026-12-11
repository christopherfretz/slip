#pragma once
namespace outer {
inline int keep() { return 5; }
namespace legacy {
struct Widget { int x; };
inline int f() { return 1; }
inline int y() { return 2; }
inline int z() { return 3; }
#include "gen/rel.inc"
#include "gen/rooted.inc"
}
}
