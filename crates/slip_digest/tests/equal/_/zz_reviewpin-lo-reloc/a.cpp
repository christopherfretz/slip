// std: c++20
// Review of PR #61: a relocation through a friend template head whose own
// type-constraint holds a requires-expression (the left-out invariant gap).
template<class X, bool Flag> concept CB = Flag;
namespace legacy { struct X {}; int g(X); }
template<class U, CB<requires(U a) { legacy::g(a); }> V> struct In;
template<class W> struct S {
  template<class U, CB<requires(U a) { legacy::g(a); }> V> friend struct ::In;
};
S<legacy::X> s;
