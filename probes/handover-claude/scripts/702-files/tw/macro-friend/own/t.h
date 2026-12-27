#pragma once
namespace legacy {
struct Base { int v; };
struct Arg : Base {};
struct Own : Base { friend int take(const Own &) { return 5; } };
inline int take(const Base &) { return 1; }
}
#define TAKE(E) take(E)
