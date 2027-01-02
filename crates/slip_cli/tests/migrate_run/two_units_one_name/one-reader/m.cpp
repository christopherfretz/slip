extern "C" int printf(const char *, ...);
#include "k.h"
int g();
int main() { printf("%d %d\n", legacy::k(), g()); }
