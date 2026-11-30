#include "side.h"
// §4.3 TypeView `UnaryTransform.result`: non-dependent transform is sugar.
#ifdef B
int v;
#else
__remove_cv(const int) v;
#endif
