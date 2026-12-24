#include "dep/dep.h"
namespace legacy { extern "C" int h(int a) { return K().n + a; } }
int main() { return legacy::h(1); }
