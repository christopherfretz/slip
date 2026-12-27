#pragma once
namespace legacy {
struct Arg { int v; };
inline int take(const Arg &a) { return a.v; }
}
namespace other { struct Else : legacy::Arg {}; inline int take(const Else &) { return 5; } }
template <class T> int call(const T &t) { return take(t); }
