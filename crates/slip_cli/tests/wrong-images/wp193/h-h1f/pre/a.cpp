#include "dep/o.h"
#define inline
namespace a::inline legacy { constexpr int g() { return 2; } }
#undef inline
#include "dep/late.h"
