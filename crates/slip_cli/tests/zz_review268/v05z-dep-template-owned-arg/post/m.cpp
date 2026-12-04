#include "d.h"
namespace acme __attribute__((visibility("hidden"))) { struct S {}; }
int u() { return legacy::tf(acme::S()); }
