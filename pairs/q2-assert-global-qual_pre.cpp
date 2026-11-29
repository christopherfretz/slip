#include <cassert>
namespace legacy { int f(); int g(); }
void check() {
    assert(::legacy::f());
}
