#include "dep/dep.h"
extern "C" int c(int v) { return v; }
namespace acme { int g() { return c(); } }
int main() { return acme::g(); }
