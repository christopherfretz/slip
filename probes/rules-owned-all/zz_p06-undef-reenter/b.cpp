#define POST 1
#include "own.h"
#include "dep.h"
#undef G_UndefT
#include "own.h"
int use(acme::UndefT* p) { return acme::g(p); }
