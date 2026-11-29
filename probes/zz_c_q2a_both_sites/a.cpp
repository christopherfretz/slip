namespace acme {
template <class T> struct Tm { friend int gf(Tm) { return 1; } };
template <class T> struct S {
  template <class U> friend auto hf(S, U u) -> decltype(gf(Tm<int>{}), U{}) { return u; }
  friend int hg(S, decltype(gf(Tm<int>{})) n) { return n; }
};
template <class U> auto hf(S<int>, U u) -> decltype(gf(Tm<int>{}), U{});
int hg(S<int>, int);
S<int> si;
}
namespace legacy { int u() { return acme::hf(acme::si, 2) + acme::hg(acme::si, 3); } }
