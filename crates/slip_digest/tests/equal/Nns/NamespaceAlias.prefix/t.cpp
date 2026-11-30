#include "side.h"
// §4.6 Nns `NamespaceAlias.prefix`: prefix on namespace alias is sugar.
namespace o { namespace a { template <class T> void h(T); } namespace al = a; }
#ifdef B
namespace o { template <class T> void f(T t) { ::o::al::h(t); } }
#else
namespace o { template <class T> void f(T t) { al::h(t); } }
#endif
