// std: c++20
#include "side.h"
// `l.legacy::P::m()` looks `legacy` up in the class of `l` first, for each
// specialization (Kiln WP-5770 records what it finds there). On side B the base
// `H` has a `legacy` of its own, so `f<H>` calls `OP::m` and not `legacy::P::m`,
// as with clang++ 19 (g++ 14 calls `legacy::P::m` on both sides).
// The record is not written: the definition of `f<H>` names what it calls.
namespace legacy { struct P { int m(); }; }
struct OP { int m(); };
struct H : OP {
#ifdef B
  struct legacy { typedef OP P; };
#endif
};
template <class T> int f(T) {
  struct L : T, legacy::P {} l;
  return l.legacy::P::m();
}
int g() { return f(H{}); }
