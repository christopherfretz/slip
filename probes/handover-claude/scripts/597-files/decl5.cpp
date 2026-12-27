namespace std { template<class T> struct initializer_list { const T* b; decltype(sizeof 0) n; const T* begin() const; const T* end() const; }; }
template<class T> struct O { void q(); struct I { void m(); }; template<class U> void t(U); static int st; O(); ~O(); enum class En : int; };
template<class T> void O<T>::q() {} template<class T> void O<T>::I::m() {} template<class T> template<class U> void O<T>::t(U) {}
template<> void O<int>::q() {}
template<> template<> void O<int>::t<int>(int) {}
template<> template<class U> void O<char>::t(U) {}
template<> int O<int>::st = 1;
template<> struct O<int>::I { int z; };
template<> O<int>::O() {}
template void O<long>::q();
template struct O<long>::I;
template void O<long>::t<int>(int);
extern template struct O<short>;
template<class T> struct Fr { template<class U> friend struct O; friend void O<T>::q(); friend void O<int>::q(); };
namespace n { struct S { S(); ~S(); S operator+(int); operator int(); struct In; enum Q : int; static int a[2]; }; int f(); enum class Z : int; extern int ev; }
n::S::S() {} n::S::~S() {} n::S n::S::operator+(int) { return *this; } n::S::operator int() { return 0; }
struct n::S::In {}; enum n::S::Q : int { q1 }; enum class n::Z : int {}; int n::ev = 0;
template<class T> int vt = 0; template<> int vt<int> = 1; template int vt<char>; template<class T> int vt<T*> = 2;
template<class T> concept C = true; template<class T, class U> concept C2 = true;
C2<int> auto z = 1; template<C2<int> T> void c1(); auto lam = [](C auto a) requires C<int> { return a; }; void w() { C auto l = 1; for (C auto e : {1, 2}) {} }
struct B { void n(); void n(int); int v; }; struct D1 : B { using B::n; using B::v; void k() { n(); n(1); v = 1; } };
struct P { P(int); }; struct P2 : P { using P::P; }; P2 p2(1);
struct Agg { union { int u1; }; int arr[3]; }; Agg ag = { .u1 = 1, .arr = { [1] = 2 } }; Agg ag2[] = { [0].arr[1] = 1 };
typedef n::S TS; using n::S;
int g1 = __builtin_offsetof(Agg, arr[1]);
