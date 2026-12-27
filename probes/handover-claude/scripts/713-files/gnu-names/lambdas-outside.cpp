#include <functional>
int g();
namespace legacy {
struct S { int v = 0; };
struct M { std::function<int(S)> f = [](S s) { return s.v + 1; }; int n = [] { S s; return s.v + g(); }(); };
inline std::function<int(S)> inl = [](S s) { return s.v + 2; };
std::function<int(S)> plain = [](S s) { return s.v + 3; };
static std::function<int(S)> stat = [](S s) { return s.v + 4; };
template <class T> struct Opt { std::function<int(T)> f; template <class F> Opt(const char *, F x) : f(x) {} };
Opt<S> opt("x", [](S s) { return s.v + 5; });
struct D { static std::function<int(S)> m; static inline std::function<int(S)> i = [](S s) { return s.v + 6; }; };
std::function<int(S)> D::m = [](S s) { return s.v + 7; };
template <class T> std::function<int(T)> var = [](T s) { return s.v + 8; };
inline int deflt(std::function<int(S)> f = [](S s) { return s.v + 9; }) { return f(S()); }
struct A { virtual ~A() {} virtual int a() { return 1; } int x = 0; };
struct B { virtual ~B() {} virtual int b() { return 1; } int y = 0; };
struct C : A, B { int b() override { return 2; } };
struct V : virtual B { int b() override { return 3; } };
inline int guarded = g();
template <class T> struct Q { static int q; };
template <class T> int Q<T>::q = g();
inline thread_local int tl = g();
}
int main() { legacy::S s; legacy::M m; legacy::C c; legacy::V v; legacy::B *b = &c, *w = &v;
return m.f(s) + m.n + legacy::inl(s) + legacy::plain(s) + legacy::stat(s) + legacy::opt.f(s) + legacy::D::m(s) + legacy::D::i(s) + legacy::var<legacy::S>(s) + legacy::deflt() + b->b() + w->b() + legacy::guarded + legacy::Q<int>::q + legacy::tl; }
