
#include "t.h"
namespace acme { namespace detail { inline int Take(short) { return 9; } } }
int other() { return EXPECT_TAKE(short(1)); }
