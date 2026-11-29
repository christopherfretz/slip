namespace acme {
template <class T> struct S {};
template <class T> struct S<T *> { struct In { friend int pf(In) { return 1; } }; template <class U> struct Tn { friend int pt(Tn) { return 2; } }; };
S<int *>::In sp; S<int *>::Tn<long> st;
}
namespace legacy { int u() { return pf(acme::sp) + pt(acme::st); } }
