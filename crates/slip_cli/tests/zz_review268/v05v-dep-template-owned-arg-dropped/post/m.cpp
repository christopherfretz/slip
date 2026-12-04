#include "d.h"
namespace acme { struct S {}; }
int u() { return legacy::tf(acme::S()); }
