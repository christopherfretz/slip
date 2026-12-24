namespace legacy { namespace detail { inline int k() { return 3; } }
#include "s.inc"
inline int f() { return k(); } }
int o();
int main() { return legacy::f() + o(); }
