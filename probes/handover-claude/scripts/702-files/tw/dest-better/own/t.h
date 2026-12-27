#pragma once
namespace legacy {
struct Base { int v; };
struct Arg : Base {};
inline int take(const Base &) { return 1; }
}
namespace acme { inline int take(const legacy::Arg &) { return 2; } }
