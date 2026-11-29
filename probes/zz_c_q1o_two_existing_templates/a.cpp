namespace acme {
template <class T> struct R;
template <class T> struct S { friend int f(S, R<T>); };
template <class T> struct R { friend int f(S<T>, R) { return 1; } };
S<int> si; R<int> ri;
}
namespace legacy { int u() { return f(acme::si, acme::ri); } }
