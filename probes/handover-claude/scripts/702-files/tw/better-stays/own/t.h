#pragma once
namespace legacy {
struct Base { int v; };
struct Arg : Base {};
inline int take(const Base &) { return 1; }
inline int take(const Arg &) { return 2; }
}
