#pragma once
namespace legacy {
struct Arg { int v; };
inline int operator+(const Arg &a, const Arg &b) { return a.v + b.v; }
inline int beside() { return 3; }
}
