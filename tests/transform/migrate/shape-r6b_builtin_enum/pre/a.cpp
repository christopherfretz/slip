#include "dep/acme_op.h"
namespace legacy {
enum Bits { r = 1, w = 2 };
constexpr int g() { return r | w; }
}
using legacy::g;
static_assert(g() == 3);
