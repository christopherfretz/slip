#include "../head.h"
#define MX(a) a
template <class T> struct G { explicit(sizeof(MX(void_t<typename T::Nope> *)) > 0) G(T) {} };
G g{n::S{}};
