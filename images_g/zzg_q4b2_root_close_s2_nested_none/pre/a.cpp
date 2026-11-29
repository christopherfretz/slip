#include "x.h"
int f(legacy::Y &y) { return y.v + detail::W{}.v + detail::w2() + legacy::T{}.v; }
