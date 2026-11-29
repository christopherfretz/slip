#include "x.h"
int f(acme::Y &y) { return y.v; }
int fp(legacy::P &p) { return p.v + legacy::s2(); }
