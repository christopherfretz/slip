#include "side.h"
// §4.3 TypeView `QualifiedArray.quals`: cv-qualifiers on array sugar.
using A = int[4];
#ifdef B
extern volatile const int v[4];
#else
extern const volatile A v;
#endif
