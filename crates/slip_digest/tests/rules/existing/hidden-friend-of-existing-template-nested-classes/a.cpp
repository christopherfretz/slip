namespace acme {
template <class T> struct Outer {
  struct Mid { struct Inner { friend int hf(Inner) { return 1; } }; };
  template <class U> struct In { friend int tf(In) { return 2; } };
};
Outer<int>::Mid::Inner oi;
Outer<int>::In<long> ol;
struct C { template <class T> struct N { friend int nf(N) { return 3; } }; };
C::N<int> cn;
}
namespace legacy { int g() { return 4; } }
int u() { return hf(acme::oi) + tf(acme::ol) + nf(acme::cn) + legacy::g(); }
