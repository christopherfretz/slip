#include "s.h"
#define B(N) namespace legacy { } int N::S::m() { return v; }
B(legacy)
namespace legacy { int w() { return 0; } }
