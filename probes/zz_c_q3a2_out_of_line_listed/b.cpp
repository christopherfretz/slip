namespace acme {
template <class T> struct Outer { struct Inner; };
template <class T> struct Outer<T>::Inner { friend int hf(Inner) { return 1; } };
Outer<int>::Inner oi;
}
namespace acme { int u() { return hf(acme::oi); } }
