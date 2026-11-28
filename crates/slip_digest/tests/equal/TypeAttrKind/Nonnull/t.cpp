#include "side.h"
// §4.3 TypeAttrKind `Nonnull`: sugar.
#ifdef B
int *v;
#else
int *_Nonnull v;
#endif
