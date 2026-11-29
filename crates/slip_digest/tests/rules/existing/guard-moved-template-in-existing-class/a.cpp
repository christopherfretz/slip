namespace legacy { template <class T> struct M { friend int mf(M) { return 1; } }; }
namespace acme {
struct C { legacy::M<int> m; };
template <class T> struct E { friend int ef(E) { return 2; } };
E<legacy::M<long>> em;
C c;
}
int u() { return mf(acme::c.m) + ef(acme::em); }
