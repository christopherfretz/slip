#include <cassert>
namespace acme { int f(); int g(); }
void check() {
    assert(1==::acme::f());
}
