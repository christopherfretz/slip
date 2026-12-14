#include "h.h"
auto use_never_defined = &legacy::never_defined;
int use_a() { return legacy::defined_in_b(); }
