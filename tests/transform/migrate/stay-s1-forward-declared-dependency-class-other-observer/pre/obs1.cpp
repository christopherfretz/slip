#include "fwd.h"
namespace legacy {
constexpr bool has_ptr(DepClass *p) { return p != nullptr; }
}
static_assert(!legacy::has_ptr(nullptr));
