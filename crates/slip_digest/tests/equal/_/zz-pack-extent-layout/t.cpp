// std: c++26
#include "side.h"
// Review probe (Kiln WP-5465 at the pin): an instantiated `sizeof...` and
// pack index now keep the pattern's written extent, and so do their
// parents. Side B only lays the same pattern out differently, so the
// instantiations' digests must stay equal: no written extent may reach a
// digest. (An init-capture pack's `sizeof...` is left out: the digest
// refuses it on main and at the head alike, `TemplateTables/size_of_pack_origin`.)
int g(int);
template <int... N> struct S { static constexpr int v = sizeof...(N); };
#ifdef B
template <class... T> int f(T... t) {
  return   (long) sizeof...( t )
       +  g( t...[ 0 ] )
;
}
template <int... N> int h() {
  int a =   static_cast< int >( sizeof...( N ) ) ;
  return  a  *  ( int ) sizeof...( N ) ;
}
#else
template <class... T> int f(T... t) {
  return (long)sizeof...(t) + g(t...[0]);
}
template <int... N> int h() {
  int a = static_cast<int>(sizeof...(N));
  return a * (int)sizeof...(N);
}
#endif
int x = f(1, 2L, 3u);
int y = h<4, 5, 6>();
int w = S<1, 2>::v;
