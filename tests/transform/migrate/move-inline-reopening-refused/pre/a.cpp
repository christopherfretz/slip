#include "dep/inline_ns.h"
namespace legacy {
namespace v1 {
constexpr int mover() { return 2; }
}
}
static_assert(legacy::mover() == 2);
