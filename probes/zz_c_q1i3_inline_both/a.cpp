namespace acme { inline namespace v1 { template <class T> struct S { friend int hf(S) { return 1; } }; S<int> si; } }
namespace legacy { inline namespace v1 { template <class T> struct M { friend int mf(M, acme::S<T>) { return 2; } }; M<int> mi; } }
int u() { return hf(acme::si) + mf(legacy::mi, acme::si); }
