#include "own.h"
#include "dep.h"
#undef G_UndefT
#include "own.h"
int use(legacy::UndefT* p) { return legacy::g(p); }
