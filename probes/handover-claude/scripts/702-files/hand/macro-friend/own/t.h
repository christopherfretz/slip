#pragma once
namespace legacy {
struct Base { int v; };
struct Arg : Base {};
struct Own : Base { friend int take(const Own &) { return 5; } };
}
namespace acme { inline int take(const ::legacy::Base &) { return 1; } }
#define TAKE(E) ::acme::take(E)
