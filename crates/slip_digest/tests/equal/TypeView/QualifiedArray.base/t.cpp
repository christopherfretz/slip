#include "side.h"
// §4.3 TypeView `QualifiedArray.base`: two array typedefs under const.
using A = int[4]; using Q = int[4];
#ifdef B
extern const Q v;
#else
extern const A v;
#endif
