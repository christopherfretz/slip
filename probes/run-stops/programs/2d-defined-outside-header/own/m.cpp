#include "s.h"
struct legacy::S { int v = 7; };
int legacy::g(const S &s) { return s.v; }
int main() { return legacy::g({}); }
