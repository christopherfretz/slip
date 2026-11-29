namespace acme { template <class T> struct S { friend int hf(S) { return 1; } }; template <class T> using AS = S<T>; }
namespace legacy { template <class T> using LA = acme::S<T>; template <class T> struct M { friend int mf(M) { return 2; } }; LA<int> a; acme::AS<long> b; }
namespace acme { template <class T> using AM = legacy::M<T>; AM<int> am; }
int u() { return hf(legacy::a) + hf(legacy::b) + mf(acme::am); }
