#include "swap.h"
namespace n1 { struct A : Base0 {}; R1 f(Base0); }
namespace n2 { struct B : Base0 {}; R2 f(Base0); }
template <class T> using R = decltype(f(mk<T>()));
R<n1::A> a;
R<n2::B> b;
#ifdef PROOF
static_assert(sizeof(R<n1::A>) == sizeof(R1) && sizeof(R<n2::B>) == sizeof(R2), "A's f is n1::f, B's is n2::f");
#endif
