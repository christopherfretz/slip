namespace acme {
template <class T> struct S { friend bool operator==(S, S) { return true; } friend int hf(S) { return 1; } };
S<int> si;
}
namespace acme { int g() { return 2; } }
int u() { return hf(acme::si) + (acme::si == acme::si) + acme::g(); }
