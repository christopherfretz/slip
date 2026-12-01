#include "side.h"
// WP-214: a constructor template of a class that is not a template: in_template, so its list is a pattern record.
#ifdef B
struct P { int a, b; template<class U> P(U u) : b(u) {} };
#else
struct P { int a, b; template<class U> P(U u) : a(u) {} };
#endif
