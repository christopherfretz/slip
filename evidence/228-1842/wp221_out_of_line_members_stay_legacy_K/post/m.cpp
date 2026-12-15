#include "x.h"
int main() { return acme::R<int>::get() == 1 && acme::R<char>::h == 2 && acme::S::x == 3 && acme::S{}.f() == 3 && legacy::K{}.v == 0 ? 0 : 1; }
