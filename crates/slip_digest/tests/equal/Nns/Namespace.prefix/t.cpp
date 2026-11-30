#include "side.h"
// §4.6 Nns `Namespace.prefix`: canonical Namespace drops prefix.
namespace o { namespace n { template <class T> void h(T); } }
#ifdef B
namespace o { template <class T> void f(T t) { ::o::n::h(t); } }
#else
namespace o { template <class T> void f(T t) { n::h(t); } }
#endif
