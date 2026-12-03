#include "x.h"
int pick(legacy::F f) { return 0; }
int pick(unsigned) { return 1; }
int main() { return pick(legacy::fx | legacy::fy) + legacy::K{}.v; }
