#include "x.h"
int pick(acme::F f) { return 0; }
int pick(unsigned) { return 1; }
int main() { return pick(acme::fx | acme::fy) + acme::K{}.v; }
