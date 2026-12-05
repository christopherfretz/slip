#include "side.h"
// §4.3 TypeView `Elaborated.keyword`: struct against class.
struct S {};
#ifdef B
class S v;
#else
struct S v;
#endif
