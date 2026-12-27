#include "dep/dep.h"
namespace legacy { struct X { int f(); static int s; }; }
int X::f() { return s; }
int X::s = 7;
int main() { return X{}.f(); }
