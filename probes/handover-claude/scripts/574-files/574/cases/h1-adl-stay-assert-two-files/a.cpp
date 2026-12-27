#include "dep/dep.h"
namespace legacy { int hook(const B &) { return 4; } static_assert(true); }
int main() { return legacy::call(legacy::B()); }
