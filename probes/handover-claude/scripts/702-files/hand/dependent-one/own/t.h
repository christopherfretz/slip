#pragma once
namespace legacy {
struct Arg { int v; };
}
namespace acme { inline int take(const ::legacy::Arg &a) { return a.v; } }
template <class T> int call(const T &t) { return ::acme::take(t); }
