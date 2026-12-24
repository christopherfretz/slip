#include "dep/dep.h"
namespace acme { extern "C" int h(int a) { return a; } }
int main() { return &acme::h == &acme::h ? 1 : 2; }
