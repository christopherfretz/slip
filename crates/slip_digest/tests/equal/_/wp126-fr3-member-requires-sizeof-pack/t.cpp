#include "side.h"
// WP-126 FR3 (kills the review's M4): a member class template of a class
// template whose head's requires-clause counts its own pack (`sizeof...(Ts)`,
// a `SizeOfPackExpr` naming a type parameter: the profile's
// `D_TEMPLATE_PARM` depth, relative to the head), befriended from a member
// class template, requalified. Not instantiated: clang 19 rejects this
// redeclaration on both sides once `S` is instantiated ("requires clause
// differs").
template<class T> struct O {
  template<class... Ts> requires (sizeof...(Ts) > 0) struct In;
  template<class V> struct S {
#ifdef B
    template<class... Ts> requires (sizeof...(Ts) > 0) friend struct O::In;
#else
    template<class... Ts> requires (sizeof...(Ts) > 0) friend struct In;
#endif
  };
};
