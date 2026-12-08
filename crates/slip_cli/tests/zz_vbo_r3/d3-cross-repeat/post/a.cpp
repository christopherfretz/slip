namespace acme { inline int unrelated() { return 0; } }
namespace kit {
template <unsigned I, class T, int N = sizeof(pick((T *)0))> struct H { int h; int get() { return h + N; } };
}
namespace acme::v2 {
struct X { int v; };
char pick(const void *);
int a1(X x) { kit::H<0, X> h{x.v}; return h.get(); }
int a2(X x) { kit::H<0, X> h{x.v + 1}; return h.get(); }
int b1(X x) { kit::H<1, X> h{x.v}; return h.get(); }
long pick(X *);
int b2(X x) { kit::H<1, X> h{x.v + 1}; return h.get(); }
}
int main() { acme::v2::X x{3}; return acme::v2::a1(x) + acme::v2::a2(x) + acme::v2::b1(x) + acme::v2::b2(x); }
