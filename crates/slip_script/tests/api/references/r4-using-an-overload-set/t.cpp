namespace n {
struct f {};
void f(int);
void f(long);
}
using n::f;
namespace n {
void f(char*);
}
struct B {
  void m(int);
  void m(long);
};
struct D : B {
  using B::m;
  void m(long);
};
void g() { f(1); }
