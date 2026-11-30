#include "side.h"
// §4.3 TypeView `Attributed.kind`: nullability kinds are sugar.
#ifdef B
int *_Nullable v;
#else
int *_Nonnull v;
#endif
