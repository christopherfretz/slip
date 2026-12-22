namespace m {
class Z;
int k();
}
namespace n {
class X;
class X;
class Y;
int f();
template <class T> void t(T) {}
template <class T> void t2(T) {}
template <> void t<int>(int) {}
template <class T> struct S {
  void g() {}
  void h() {}
};
template <> void S<int>::g() {}
}
using n::f;
