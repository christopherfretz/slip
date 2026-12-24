namespace other { namespace detail { inline int k() { return 4; } }
#include "s.inc"
inline int f() { return k(); } }
int o() { return other::f(); }
