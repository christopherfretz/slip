#include "dep/dep.h"
#include "f0.h"
namespace legacy { int f0() { return K(); } }
int b();
int main() { return legacy::f0() + b(); }
