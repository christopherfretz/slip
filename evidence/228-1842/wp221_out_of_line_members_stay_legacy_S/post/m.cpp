#include "x.h"
int main() { return acme::R<int>::get() == 1 && acme::R<char>::h == 2 && legacy::S::x == 3 && legacy::S{}.f() == 3 && acme::K{}.v == 0 ? 0 : 1; }
