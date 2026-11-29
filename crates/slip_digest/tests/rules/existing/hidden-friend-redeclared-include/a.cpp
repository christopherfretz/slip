#include "s.h"
namespace acme { S<int> si; }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::si) + acme::hf(acme::si) + legacy::g(); }
