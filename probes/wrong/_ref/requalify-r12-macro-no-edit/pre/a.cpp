#include "dep/dep.h"
#define NS legacy::
namespace legacy {
constexpr int mine = 2;
}
constexpr int g() { return NS dep + legacy::mine; }
static_assert(g() == 9);
