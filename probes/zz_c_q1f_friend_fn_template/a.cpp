namespace acme { template <class T> struct S { template <class U> friend int tf(S, U) { return 1; } }; S<int> si; }
namespace legacy {
struct Tag {};
template <class T> struct M { template <class U> friend int mf(M, U) { return 2; } };
M<acme::S<int>> mm;
int u() { return tf(acme::si, Tag{}) + mf(mm, acme::si); }
}
