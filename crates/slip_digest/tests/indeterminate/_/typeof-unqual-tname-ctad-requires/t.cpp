#include "side.h"
// WP-106 FR2 (SF2 / X12): Outer<_Atomic int> is clean; caller_g keys g via expr_profile::ctad -> write_template_name(Qualified), killing lost_sugar_tname_cause mutant while caller_f stays determinate.
template <class X> struct Outer { template <class V> struct A { A(V); }; };
Outer<_Atomic int> *clean_outer;
template <class T> void f(T t) requires (sizeof(Outer<_Atomic int>::A(t)) > 0);
template <class T> void g(T t) requires (sizeof(Outer<__typeof_unqual__(_Atomic int)>::A(t)) > 0);
template <class T> void caller_f(T t) { f(t); }
template <class T> void caller_g(T t) { g(t); }
