#include "side.h"
// §4.3 TypeView `Paren.0`: nested declarator parentheses.
#ifdef B
int ((*v));
#else
int (*v);
#endif
