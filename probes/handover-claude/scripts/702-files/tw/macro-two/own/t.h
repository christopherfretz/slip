#pragma once
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
namespace other { struct Else { int v; }; inline int take(const Else &e) { return e.v; } }
#define TAKE(E) take(E)
