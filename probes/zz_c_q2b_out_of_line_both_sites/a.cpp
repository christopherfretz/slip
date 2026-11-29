namespace acme {
template <class T> struct Tm { friend int gf(Tm) { return 1; } };
template <class T> struct Outer { struct Inner; };
template <class T> struct Outer<T>::Inner { friend int hf(Inner, decltype(gf(Tm<T>{})) n) { return n; } };
int hf(Outer<int>::Inner, int);
Outer<int>::Inner oi;
}
namespace legacy { int u() { return acme::hf(acme::oi, 1); } }
