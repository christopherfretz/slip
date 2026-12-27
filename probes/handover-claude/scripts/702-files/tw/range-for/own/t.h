#pragma once
namespace legacy {
struct Arg { int v[3]; };
inline const int *begin(const Arg &a) { return a.v; }
inline const int *end(const Arg &a) { return a.v + 3; }
inline int beside() { return 3; }
}
