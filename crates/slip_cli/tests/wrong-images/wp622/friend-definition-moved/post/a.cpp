#include "dep/dep.h"
namespace acme { extern "C" int h(int a) { return K().n + a; } }
int main() { return acme::h(1); }
