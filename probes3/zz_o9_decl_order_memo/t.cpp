#include "side.h"
#ifdef B
using AI = _Atomic int;
template <class T> struct X { int m; };
template <> struct X<int> { int n; }; template <bool> struct XB { int m; };
using T1 = X<int>;
template <class T> using UQT = __typeof_unqual__(T);
typedef UQT<const int> CI; typedef CI CI2; typedef CI2 CI3;
template <class T> struct Y { UQT<T> a; CI3 b; };
Y<AI> y2;
Y<const int> y1;
auto d1() -> decltype(XB<__is_same(CI3, int)>{});
int h1(CI3, CI2, CI);
int g1(XB<__is_same(__typeof_unqual__(AI), int)>);
int f1(T1, int (&)[1 + __is_same(__typeof_unqual__(AI), int)]);
constexpr bool k1 = __is_same(__typeof_unqual__(AI), int);
#else
using AI = _Atomic int;
template <class T> struct X { int m; };
template <> struct X<int> { int n; }; template <bool> struct XB { int m; };
using T1 = X<int>;
constexpr bool k1 = __is_same(__typeof_unqual__(AI), int);
int f1(T1, int (&)[1 + __is_same(__typeof_unqual__(AI), int)]);
int g1(XB<__is_same(__typeof_unqual__(AI), int)>);
template <class T> using UQT = __typeof_unqual__(T);
typedef UQT<const int> CI; typedef CI CI2; typedef CI2 CI3;
int h1(CI3, CI2, CI);
auto d1() -> decltype(XB<__is_same(CI3, int)>{});
template <class T> struct Y { UQT<T> a; CI3 b; };
Y<const int> y1;
Y<AI> y2;
#endif
int marker =
#ifdef B
 1;
#else
 0;
#endif
