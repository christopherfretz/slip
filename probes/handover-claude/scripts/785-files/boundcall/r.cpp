#include "w.h"
int lib::pick(Arg, long) { return 1; }
namespace acme {
int footprint() {
    using namespace util;
    int a[hit(1)]; a[0] = 0;
    return weigh(Tag<Unit>{}) + (int)(sizeof(a) / sizeof(int)) + pick(lib::Arg{}, 1);
}
}
