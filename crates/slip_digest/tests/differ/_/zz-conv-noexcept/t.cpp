#include "side.h"
// Probe - the written conversion target in a noexcept-specifier.
template<class...> using void_t = void;
struct S { operator void*(); };
#ifdef B
template<class T> void g(S s, T) noexcept(noexcept(s.operator void_t<typename T::missing>*()));
#else
template<class T> void g(S s, T) noexcept(noexcept(s.operator void_t<typename T::conv>*()));
#endif
