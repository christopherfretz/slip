#define ID(...) __VA_ARGS__
#define U using a::f
namespace a { int f(); struct S { int g(); int x; }; template<class T> struct V {}; template<class T> concept C = true; }
ID(using a::f;)
ID(using namespace a;)
ID(namespace al = a;)
ID(int a::S::g() { return 0; })
ID(template<> struct a::V<int> {};)
ID(template struct a::V<char>;)
ID(a::S s = { .x = 1 };)
ID(struct F { friend struct a::S; };)
ID(template<a::C T> void cf(T);)
void u() { U; }
template<class T> void pat() {
  using a::f; using namespace a; namespace l = a; a::S s = { .x = 1 };
  f();
}
template void pat<int>();
template<class T> struct O { struct I { void m(); int k; }; void q(); static int st; };
template<class T> void O<T>::q() {}
template<class T> void O<T>::I::m() {}
template<class T> int O<T>::st = 0;
template<> void O<int>::q() {}
