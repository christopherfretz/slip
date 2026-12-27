#pragma once
#define SEND(E) take(E)
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
inline int beside() { return 3; }
}
