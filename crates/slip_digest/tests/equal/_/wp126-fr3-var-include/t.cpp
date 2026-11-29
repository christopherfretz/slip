// std: c++20
#include "side.h"
// WP-126 FR3 variant: the friend declaration through `#include`.
template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class U> requires C<U> class X;
struct S {
#include "fr.h"
};
}
