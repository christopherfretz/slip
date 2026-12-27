#pragma once
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
inline int call(const legacy::Arg &t) { return take(t); }
