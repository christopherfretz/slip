// errors: yes
#include "side.h"
// WP-214: an identifier no lookup finds at the definition, in a class whose only base is dependent: [class.base.init]/2 looks it up at the definition, where a dependent base is not searched, so clang 19 rejects it ("member initializer 'X' does not name a non-static data member or base class"). The pattern record is failed (PatternMemInitId Ident).
template<class T> struct D : T { D() : X(1) {} };
