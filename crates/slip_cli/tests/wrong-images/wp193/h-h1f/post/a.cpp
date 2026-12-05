#include "dep/o.h"
#define inline
namespace a::inline acme { constexpr int g() { return 2; } }
#undef inline
#include "dep/late.h"
