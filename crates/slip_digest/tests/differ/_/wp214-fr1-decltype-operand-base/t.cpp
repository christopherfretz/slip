#include "side.h"
// WP-214 fix round 1 control: the same decltype in a base specifier and a field type of the template.
struct P { P(); P(int); };
P h(long);
#ifdef B
P h(int);
#endif
template<class T> struct S : decltype(h(1)) { decltype(h(1)) f; };
