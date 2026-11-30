#include "side.h"
// §4.6 TemplateName `Qualified`: qualified template name against unqualified.
namespace n { template <class T> struct A {}; }
#ifdef B
namespace n { template <class T> struct S { A<T> m; }; }
#else
namespace n { template <class T> struct S { n::A<T> m; }; }
#endif
