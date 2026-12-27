#pragma once
namespace legacy {
struct Arg { int v; friend int take(const Arg &a) { return a.v; } };
inline int beside() { return 3; }
}
