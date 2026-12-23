#pragma once
namespace legacy {
struct Arg { int v; };
inline int take(Arg a) { return a.v; }
}
#define TAKE(E) take(E)
