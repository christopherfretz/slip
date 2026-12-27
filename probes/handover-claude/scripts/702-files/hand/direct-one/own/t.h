#pragma once
namespace legacy {
struct Arg { int v; };
}
namespace acme { inline int take(const ::legacy::Arg &a) { return a.v; } }
inline int call(const legacy::Arg &t) { return ::acme::take(t); }
