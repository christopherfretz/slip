#pragma once
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
inline int inside() { return take(Arg{2}); }
}
using legacy::take;
