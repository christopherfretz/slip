#include "side.h"
// §4.3 TypeAttrKind `NullUnspecified`: sugar.
#ifdef B
int *v;
#else
int *_Null_unspecified v;
#endif
