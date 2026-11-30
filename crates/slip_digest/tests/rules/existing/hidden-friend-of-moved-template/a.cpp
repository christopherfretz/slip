namespace acme { int x() { return 1; } }
namespace legacy {
template <class T> struct S { friend int hf(S) { return 1; } friend bool operator==(S, S) { return true; } };
S<int> si;
}
int u() { return acme::x() + hf(legacy::si) + (legacy::si == legacy::si); }
