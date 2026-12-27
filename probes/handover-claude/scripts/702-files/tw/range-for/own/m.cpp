#include "t.h"
int main() { int n = 0; for (int i : legacy::Arg{{1, 2, 3}}) n += i; return n * 10 + legacy::beside(); }
