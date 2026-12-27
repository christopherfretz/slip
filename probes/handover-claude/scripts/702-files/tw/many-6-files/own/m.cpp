#include "t.h"
int part1();
int part2();
int main() { return kit::use(legacy::Arg0{1}) + kit::use(legacy::Arg3{1}) + legacy::beside() + part1() + part2(); }
