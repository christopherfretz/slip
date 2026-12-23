#pragma once
namespace legacy {
struct Arg { int v; };
}
namespace acme {
inline int take(::legacy::Arg a) { return a.v; }
}
#define TAKE(E) ::acme::take(E)
