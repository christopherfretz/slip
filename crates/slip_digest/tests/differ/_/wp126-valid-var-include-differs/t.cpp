// std: c++20
#include "side.h"
// PR #61 FR1 (SF-1): valid-both-sides replacement for
// `indeterminate/_/wp126-fr3-var-include-differs`: friend class template head
// changed through `#include "fr.h"` together with the primary template.
template<class T> concept C = sizeof(T) > 0;
template<class T> concept D = sizeof(T) > 1;
namespace N {
#ifdef B
template<class U> requires D<U> class X;
#else
template<class U> requires C<U> class X;
#endif
struct S {
#include "fr.h"
};
}
