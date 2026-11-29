#include "stay.h"
namespace legacy {
constexpr int m() { return 2; }
}
static_assert(legacy::s() == 1);
static_assert(legacy::m() == 2);
