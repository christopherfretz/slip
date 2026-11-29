#include <cassert>
namespace acme { int f(); int g(); }
void check() {
    assert(acme::f()
           == 1);
}
