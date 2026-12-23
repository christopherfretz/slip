#pragma once
namespace legacy {
struct Arg { int v; };
}
namespace acme {
inline int take(::legacy::Arg a) { return a.v; }
}
namespace legacy { using ::acme::take; }
#define TAKE(E) take(E)
