#pragma once
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
template <class T> int call(const T &t) { return take(t); }
