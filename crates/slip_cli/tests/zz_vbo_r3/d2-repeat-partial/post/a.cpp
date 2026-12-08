namespace acme { inline int unrelated() { return 0; } }
namespace kit {
template <unsigned I, class T, bool = sizeof(pick((T *)0)) == 1> struct H { int h; int get() { return h; } };
template <unsigned I, class T> struct H<I, T, false> { int h; int get() { return h + 50; } };
}
namespace acme::v2 {
struct X { int v; };
char pick(const void *);
int a1(X x) { kit::H<0, X> h{x.v}; return h.get(); }
int a2(X x) { kit::H<0, X> h{x.v + 1}; return h.get(); }
int pick(X *);
}
int main() { acme::v2::X x{3}; return acme::v2::a1(x) + acme::v2::a2(x); }
