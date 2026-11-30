// std: c++20
// PR #61 FR1 (SF-2): relocation through a friend template head whose own
// type-constraint holds a requires-expression.
template<class X, bool Flag> concept CB = Flag;
namespace acme { struct X {}; int g(X); }
template<class U, CB<requires(U a) { acme::g(a); }> V> struct In;
template<class W> struct S {
  template<class U, CB<requires(U a) { acme::g(a); }> V> friend struct ::In;
};
S<acme::X> s;
