#pragma once
namespace legacy {
struct Arg { int v; };
}
namespace acme { inline int take(const ::legacy::Arg &a) { return a.v; } }
namespace other { struct Else : legacy::Arg {}; inline int take(const Else &) { return 5; } }
template <class T> int call(const T &t) { return ::acme::take(t); }
