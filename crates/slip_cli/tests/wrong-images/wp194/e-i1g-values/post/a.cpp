namespace a { inline namespace a { inline namespace legacy { constexpr int f() { return 1; } } } }
namespace other { struct a { struct legacy {}; struct acme {}; };
#define X struct S :
#include "b.h"
; }
#include "b.h"
namespace a::a { constexpr int g(long) { return 1; } constexpr bool zz_check_0 = g(0) == 2; }
