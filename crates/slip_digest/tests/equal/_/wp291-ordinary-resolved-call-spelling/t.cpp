#include "side.h"

constexpr int f() { return 1; }
#ifdef B
#define CALLEE ::f
#else
#define CALLEE f
#endif

int ordinary() { return CALLEE(); }
template<class T> int ordinary_template() { return CALLEE(); }
template int ordinary_template<int>();
template<class T> int ordinary_constraint() requires (CALLEE() > 0) { return 1; }
