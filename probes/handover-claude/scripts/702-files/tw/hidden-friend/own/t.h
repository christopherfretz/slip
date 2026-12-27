#pragma once
namespace legacy {
struct Base { int v; };
struct Arg : Base { friend int take(const Arg &) { return 2; } };
inline int take(const Base &) { return 1; }
}
