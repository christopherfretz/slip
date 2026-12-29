#include "lib.h"
#include <cassert>
// assert() passes __PRETTY_FUNCTION__ of the enclosing function to the failure handler.
namespace legacy::proj {
struct Parser { int (*h)(int) = nullptr; int handle(int x) { assert(nullptr != h); return h(x); } };
int twice(int x) { return 2 * x; }
}
int main() { legacy::proj::Parser p; p.h = &legacy::proj::twice; return p.handle(0); }
