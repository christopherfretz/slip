namespace acme { inline int unrelated() { return 0; } }
namespace kit {
template <unsigned I, class T, int N = sizeof(pick((T *)0))> struct H { int h; int get() { return h + N; } };
}
namespace legacy {
struct X { int v; };
char pick(const void *);
int a1(X x) { kit::H<0, X> h{x.v}; return h.get(); }
int b1(X x) { kit::H<1, X> h{x.v}; return h.get(); }
int pick(X *);
int a2(X x) { kit::H<0, X> h{x.v + 1}; return h.get(); }
int b2(X x) { kit::H<1, X> h{x.v + 1}; return h.get(); }
}
int main() { legacy::X x{3}; return legacy::a1(x) + legacy::a2(x) + legacy::b1(x) + legacy::b2(x); }
