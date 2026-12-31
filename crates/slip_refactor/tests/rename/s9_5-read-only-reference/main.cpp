namespace n { void f(int) {} }
#include "use.h"
void h() { n::f(2); }
