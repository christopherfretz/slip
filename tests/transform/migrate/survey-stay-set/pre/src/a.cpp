#include "dep/dep.h"
namespace legacy {
template <typename T> struct Box { T v; };
template <> struct Box<int> { int v; };
int never_def();
int mover_fn() { return 2; }
}
auto use_never_def = &legacy::never_def;
int main() {
    legacy::Box<int> b{1};
    return b.v + legacy::dep_only() + legacy::mover_fn();
}
