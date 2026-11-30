#include "side.h"
// §4.3 TypeView `Attributed.modified`: modified type under attribute is sugar.
using P = int *;
#ifdef B
int *_Nonnull v;
#else
P _Nonnull v;
#endif
