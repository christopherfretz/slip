#include "default-arg-dependent.h"
namespace acme { struct E { int v; }; }
constexpr int x = sizeof(touch(acme::E{}));
int main() { return 7; }
