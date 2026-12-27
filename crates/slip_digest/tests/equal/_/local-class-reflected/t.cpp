// std: c++26
#include "side.h"
// digest §4.3: the reflection of a local class is digested, in a body and as
// an argument.
template <auto V> int q = 0;
int f() { struct X {}; constexpr bool same = ^^X == ^^X; return same + q<^^X>; }
