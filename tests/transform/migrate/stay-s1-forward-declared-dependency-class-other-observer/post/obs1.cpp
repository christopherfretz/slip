#include "fwd.h"
namespace acme {
constexpr bool has_ptr(legacy::DepClass *p) { return p != nullptr; }
}
static_assert(!acme::has_ptr(nullptr));
