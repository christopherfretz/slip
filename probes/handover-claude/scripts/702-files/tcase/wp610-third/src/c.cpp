
#include "t.h"
namespace acme { namespace detail { inline int Take(short) { return 9; } } }
int third() { return EXPECT_TAKE(short(1)) + EXPECT_TAKE(1L); }