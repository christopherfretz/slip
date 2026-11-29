namespace lib { struct X {};
#ifdef B
int make(X) noexcept;
#endif
}
template <class T> char make(T);
lib::X x;
template <class T> void g(T) noexcept(sizeof(make(x)) >= 1);
namespace lib { int make(X) noexcept; }
#ifdef PROOF
template <class T> void p(T) noexcept(noexcept(make(x)));
#endif
bool u = noexcept(g(1));
template <class T> void g(T) noexcept(sizeof(make(x)) >= 1) {}
