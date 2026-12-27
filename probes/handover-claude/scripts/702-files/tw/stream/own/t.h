#pragma once
namespace legacy {
struct Out { int n = 0; };
struct Arg { int v; };
inline Out &operator<<(Out &o, const Arg &a) { o.n += a.v; return o; }
inline int beside() { return 3; }
}
