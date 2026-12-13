#include "num.h"
using namespace legacy;
template <typename T> static bool fits(T N) { return N == static_cast<unsigned>(N); }
int user(unsigned long x) { return fits(x) ? 1 : 0; }
