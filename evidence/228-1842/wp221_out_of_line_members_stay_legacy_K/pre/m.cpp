#include "x.h"
int main() { return legacy::R<int>::get() == 1 && legacy::R<char>::h == 2 && legacy::S::x == 3 && legacy::S{}.f() == 3 && legacy::K{}.v == 0 ? 0 : 1; }
