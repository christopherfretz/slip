#include <cassert>
namespace legacy { int f(); int g(); }
void check() {
    assert(1==legacy::f());
}
