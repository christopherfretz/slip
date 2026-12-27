#include "a.h"
int b();
int main() { int (*volatile f)(int) = &old::pick; return f(4) * 2 + b() ; }
