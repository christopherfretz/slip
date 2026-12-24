#include "dep/dep.h"
namespace legacy { extern "C" int h(int a) { return a; } }
int main() { return legacy::h(1) + acme::h(2); }
