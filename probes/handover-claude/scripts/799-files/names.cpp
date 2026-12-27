#include <string>
#include <vector>
#include <algorithm>
extern int sink(const char *, int);
namespace lib { template <class T, class U = int> struct Box { T v; Box(T t) : v(t) {} ~Box() { sink("box", (int)v); } template <class V> V as() const { return sink("as", 1) + V(v); } };
inline namespace v1 { enum class E { a, b }; template <E e, class... A> int pick(A... a) { return sink("pick", (int)sizeof...(a) + (int)e); } } }
namespace { struct Hid { int m() { return sink("hid", 2); } }; int helper(Hid h) { return h.m() + sink("helper", 3); } template <class T> int hidt(T t) { return sink("hidt", t); } }
static int internal(int x) { return sink("internal", x); }
static auto globalLambda = [](int x) { return sink("gl", x); };
inline auto inlineLambda = [](auto x) { return sink("il", (int)x); };
auto second = [](int x) { return sink("second", x); };
struct Poly { virtual ~Poly(); virtual int f() const; Poly(int); operator bool() const; int operator()(int, ...) &; int operator()(int) &&; };
Poly::Poly(int i) { sink("c", i); } Poly::~Poly() { sink("d", 1); } int Poly::f() const { return sink("f", 1); }
Poly::operator bool() const { return sink("b", 1); } int Poly::operator()(int i, ...) & { return sink("o", i); } int Poly::operator()(int i) && { return sink("r", i); }
template <class F> int apply(F f) { return f(1) + sink("apply", 0); }
inline int inl() { struct Local { int g() { return sink("local", 4); } }; auto l1 = [] { return sink("l1", 1); }; auto l2 = [](auto a) { return sink("l2", a); }; static int s = sink("s", 0); return Local{}.g() + l1() + l2(3) + s; }
int outer(std::vector<std::string> v) { struct Local { int g() { return sink("local2", 5); } }; struct L2 { Local l; };
  auto a = [&](int x) { return [=](int y) { return sink("nested", x + y + (int)v.size()); }(3); };
  std::sort(v.begin(), v.end(), [](const std::string &p, const std::string &q) { return sink(p.c_str(), 1) < sink(q.c_str(), 2); });
  return apply(a) + apply([](int z) { return sink("inarg", z); }) + Local{}.g() + L2{}.l.g(); }
template <class T> auto ret(T t) -> decltype(t + 1) { return sink("ret", (int)t); }
template <class T> std::enable_if_t<sizeof(T) == 4, int> en(T) { return sink("en", 4); }
template <int N> int nn(int (&a)[N]) { return sink("nn", N); }
#if __cplusplus >= 202002L
template <class T> requires (sizeof(T) > 1) int con(T) { return sink("con", 5); }
int cc(auto x) requires (sizeof(x) > 1) { return sink("cc", 5); }
#endif
extern "C" int plain(int x) { return sink("plain", x); }
int use(int *p) { lib::Box<int> b(1); lib::Box<double, char> d(2.); int arr[3] = {}; Poly pp(1);
  int r = b.as<long>() + (int)d.as<float>() + lib::pick<lib::E::b>(1, 2.0, "x") + helper({}) + hidt(5) + hidt(Hid{}.m()) + internal(3) + globalLambda(1) + inlineLambda(2) + inlineLambda(2.5) + second(1) + pp(1, 2) + Poly(2)(3) + inl() + outer({}) + (int)ret(1.5) + en(3) + nn(arr);
#if __cplusplus >= 202002L
  r += con(3) + cc(3L);
#endif
  return r + *p; }
