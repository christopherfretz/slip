#include "side.h"
// §4.3 TypeAttrKind `NullableResult`: sugar.
#ifdef B
int *(*v)();
#else
int *_Nullable_result (*v)();
#endif
