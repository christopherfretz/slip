#include "side.h"
// Probe - the written conversion target in a default template argument (a profile).
template<class...> using void_t = void;
struct S { operator void*(); };
#ifdef B
template<class T, class = decltype(S{}.operator void_t<typename T::missing>*())> int f(T);
#else
template<class T, class = decltype(S{}.operator void_t<typename T::conv>*())> int f(T);
#endif
