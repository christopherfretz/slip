#include "t.h"
int main() { legacy::Arg a{}; legacy::Own o{}; return TAKE(a) * 10 + TAKE(o); }
