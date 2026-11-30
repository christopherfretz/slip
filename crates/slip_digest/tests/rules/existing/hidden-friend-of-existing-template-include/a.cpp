#include "s.h"
namespace acme { S<int> si; }
namespace legacy { int g() { return 2; } }
int u() { return hf(acme::si) + (acme::si == acme::si) + legacy::g(); }
