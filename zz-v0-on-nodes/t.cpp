// std: c++26
struct I { int operator[](int) const; I& operator++(); I operator++(int); int operator()(int) const; operator long() const; };
long h(I i, int* arr, int n) {
  int* p = new int[n]{1, 2};
  int a = i[1] + i(2);
  ++i; i++;
  long l = static_cast<long>(i);

  bool ne = noexcept(h(i, arr, n));
  int ar3[3] = {1, 2, 3}; for (int x : ar3) a += x;
  if constexpr (sizeof(int) == 4) { a = (a, n); }
  const char* str = "ab" "cd";
  delete[] p;
  return l + ne + a + *str;
}
template <class T> int dep(T t) { return t.foo(1) + T::bar(t) + g(t) + dep<T>(t); }
template <class T> T pi = T(3);
template <class T> struct PS {};
template <class T> struct PS<T*> { int v = sizeof(T); };
namespace NS { inline namespace V1 { int q; } enum class Col { cr, cg }; }
namespace NA = NS;
using NS::Col;
using enum NS::Col;
struct Fwd;
enum class E2 : int;
struct Self { int v; int get(this const Self& s) { return s.v; } int use() const { return this->get(); } };
int useself(Self s) { return s.get(); }
struct Loc { int f() { struct L { int g() { return 1; } }; return L().g(); } };
struct PP { int v; bool operator==(const PP&) const = default; int operator<=>(const PP&) const; };
struct Q { int v; };
bool operator==(const Q&, int);
struct Ptr { Q* q; Q* operator->() const { return q; } Q& operator*() const { return *q; } };
bool t1(PP a, PP b) { return a != b; }
bool t2(PP a, PP b) { return a < b; }
bool t3(Q q) { return 1 == q; }
bool t4(Q q) { return q != 1; }
int t5(Ptr p) { return p->v + (*p).v; }
bool t6(PP a, PP b) { return a > b; }

void g(int a, int b) {
  auto l1 = [a, &b](int x) { return a + b + x; };
  auto l2 = [=] { return a; };
  auto l3 = [c = a + 1, &d = b]() mutable { return c + d; };
  auto l4 = []<class T>(T t) { return t; };
  (void)l1(1); (void)l2(); (void)l3(); (void)l4(2);
}
template <class... T> int sum(T... t) { return (t + ... + 0); }
template <class... T> bool all(T... t) { return (... && t); }
template <class T> concept C = requires(T t) { t + 1;  };
template <class T> requires C<T> T twice(T t) { return t + t; }
template <class T> T thrice(T t) requires (sizeof(T) > 1) { return t + t + t; }
int z = sum(1, 2) + all(true, false) + twice(3);
struct M { M(int, int); };
struct A { int a; M m; A(int x) : a(x + 1), m(x, 2) {} };
template <class T> struct B { T a; M m; B(T x) : a(x + 1), m(x, 2) {} };
struct In2 { int u; int v; };
struct S9 { int a; In2 in; int b; };
S9 s4{1};
S9 s5 = {1};
