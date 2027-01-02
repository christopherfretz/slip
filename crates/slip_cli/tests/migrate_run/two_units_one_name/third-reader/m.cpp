#include "l.h"
extern "C" int printf(const char *, ...);
int legacy::k() { return 5; }
int g();
int h();
int main() { printf("%d %d %d\n", legacy::k(), g(), h()); }
