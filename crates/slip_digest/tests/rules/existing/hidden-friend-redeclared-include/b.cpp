#include "s.h"
namespace acme { S<int> si; }
namespace acme { int g() { return 2; } }
int u() { return hf(acme::si) + acme::hf(acme::si) + acme::g(); }
