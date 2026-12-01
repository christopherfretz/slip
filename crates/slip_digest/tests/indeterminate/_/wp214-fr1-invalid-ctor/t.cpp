// errors: yes
#include "side.h"
// WP-214 fix round 1 (review): an INVALID pattern constructor (unknown parameter type) with mem-initializers.
template<class T> struct S { int a; S(nosuch) : a(1) {} };
