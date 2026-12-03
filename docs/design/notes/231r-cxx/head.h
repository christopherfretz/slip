struct Base { struct X { int m; }; template <class> struct Z { int m; }; };
namespace n { struct S : Base {
#ifndef B
  struct X { int m; };
#else
  struct h { int m; };
#endif
}; }
template <class...> using void_t = void;
#ifdef PROOF
template <class U> struct Chk { static_assert(!__is_same(U, Base::X), "binds Base::X"); using type = void; };
#define VT(x) typename Chk<x>::type
#else
#define VT(x) void_t<x>
#endif
