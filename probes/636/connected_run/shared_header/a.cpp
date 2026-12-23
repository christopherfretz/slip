#include "h.h"
#include "k.h"
#define B(N) namespace legacy { } int N::f() { return 3; }
B(legacy)
namespace legacy { int w() { return 0; } }
