#include "dep/planted.h"
namespace legacy {
enum Mode { A = 1, B = 2 };
constexpr int sum() { return A + B; }
}
static_assert(legacy::sum() == 3);
