// errors: yes
#include "side.h"
// WP-214: the dependent base's template named without arguments (`Bs(1)` for the base Bs<T>): the injected-class-name of a dependent base is not found at the definition, so clang 19 rejects it.
template<class T> struct Bs { Bs(int); };
template<class T> struct D : Bs<T> { D() : Bs(1) {} };
