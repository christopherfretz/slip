#include "side.h"
// WP-106 FR1 (W2): write_args key/profile branch scans partial spec X<T, U<T>> while Y<T, T> stays determinate.
template <class T> using U = __typeof_unqual__(T);
template <class A, class C> struct X {};
template <class T> struct X<T, U<T>> {};
template <class A, class C> struct Y {};
template <class T> struct Y<T, T> {};
