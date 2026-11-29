#include "x.h"
int g(detail::Y &y) { return y.v + detail::w(); }
int detail::w() { return 0; }
