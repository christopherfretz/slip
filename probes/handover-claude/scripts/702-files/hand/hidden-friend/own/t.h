#pragma once
namespace acme { struct Base { int v; }; }
namespace legacy {
struct Arg : acme::Base { friend int take(const Arg &) { return 2; } };
}
namespace acme { inline int take(const Base &) { return 1; } }
