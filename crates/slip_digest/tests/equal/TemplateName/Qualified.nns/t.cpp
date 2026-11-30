#include "side.h"
// §4.6 TemplateName `Qualified.nns`: two qualifiers naming the same template.
namespace o { namespace n { template <class T> struct A {}; } }
#ifdef B
namespace o { template <class T> struct S { ::o::n::A<T> m; }; }
#else
namespace o { template <class T> struct S { n::A<T> m; }; }
#endif
