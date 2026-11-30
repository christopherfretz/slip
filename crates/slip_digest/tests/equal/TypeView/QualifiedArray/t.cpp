#include "side.h"
// §4.3 TypeView `QualifiedArray`: cv on array typedef against element cv.
using A = int[4];
#ifdef B
extern const int v[4];
#else
extern const A v;
#endif
