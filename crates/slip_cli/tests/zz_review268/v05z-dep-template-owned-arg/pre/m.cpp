#include "d.h"
namespace legacy __attribute__((visibility("hidden"))) { struct S {}; }
int u() { return legacy::tf(legacy::S()); }
