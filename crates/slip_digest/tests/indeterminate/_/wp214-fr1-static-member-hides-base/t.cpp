// errors: yes
#include "side.h"
// WP-214 fix round 1 variant: the class's own static data member X hides the injected-class-name of its base X. `X(1)` names no base (Kiln and clang 19: "member initializer 'X' does not name a non-static data member or base class"), so a class-scope step that finds one non-type is diagnosed: the record is failed.
struct X { X(); X(int); };
template<class T> struct S : ::X { static int X; S() : X(1) {} };
