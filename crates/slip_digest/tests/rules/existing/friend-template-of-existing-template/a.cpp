namespace acme {
template <class T> struct S { template <class U> friend int tf(S, U) { return 1; } };
S<int> si;
}
namespace legacy { int g() { return 2; } }
int u() { return tf(acme::si, 1) + legacy::g(); }
