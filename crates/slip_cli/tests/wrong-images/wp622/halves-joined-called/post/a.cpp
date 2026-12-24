#include "dep/dep.h"
namespace acme { extern "C" int h(int a) { return a; } }
int main() { return acme::h(1) + acme::h(2); }
