#include "side.h"
// §4.3 TypeAttrKind `Nullable`: sugar.
#ifdef B
int *v;
#else
int *_Nullable v;
#endif
