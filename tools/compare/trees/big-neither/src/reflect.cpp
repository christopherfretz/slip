#include "cfg/reflect.h"
namespace legacy {
int footprint() {
    using namespace util;
    return static_cast<int>(weigh(Tag<^^Unit>{}) + weigh(Tag<^^legacy::Setting>{}) + weigh(Tag<^^::vendor::Options>{}) +
                            weigh(Tag<^^Box<Unit>>{}));
}
}  // namespace legacy
