#pragma once
namespace legacy {
struct Base { int v; };
struct Arg : Base {};
}
namespace acme { inline int take(const ::legacy::Base &) { return 1; } }
namespace acme { inline int take(const legacy::Arg &) { return 2; } }
