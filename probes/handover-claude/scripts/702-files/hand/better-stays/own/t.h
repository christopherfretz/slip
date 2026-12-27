#pragma once
namespace legacy {
}
namespace acme { struct Base { int v; }; inline int take(const Base &) { return 1; } }
namespace legacy {
struct Arg : acme::Base {};
inline int take(const Arg &) { return 2; }
}
