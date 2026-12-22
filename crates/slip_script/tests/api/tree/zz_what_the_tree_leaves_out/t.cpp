// std: c++23
struct Before { int m; };
using After = Before;
template <class T> struct Two { template <class V> struct In; };
struct Fr { template <class T> template <class V> friend struct Two<T>::In; };
template <class U> concept Any = true;
template <class U> struct Req { template <class V> void m() requires Any<V>; };
struct Fq { template <class U> template <class V> friend void Req<U>::m() requires Any<V>; };
struct Def { Def() = default; Def &operator=(const Def &) = default; int k = 3; };
struct It { It operator++(int); };
struct Ex { Ex(const Ex &); };
void f(It i, Def d) {
  Def e{};
  e = d;
  i++;
  int *p = new int[]{1, 2};
  int arr[2] = {1, 2};
  auto l = [arr] {};
  try { l(); } catch (Ex x) {}
end:
}
struct Ag { int a; int b = 2; };
Ag ag{1};
void at(Before v) { _Atomic(Before) x(v); }
