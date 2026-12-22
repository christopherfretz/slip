namespace n {
int f(int);
struct P { int x; };
struct B { void b(); };
template <class T> concept C = true;
}
template <n::C T>
struct W : n::B {
  using n::B::b;
  int m(T t);
};
template <n::C T>
int W<T>::m(T t) {
  using n::f;
  using namespace n;
  P p = {.x = 1};
  return f(p.x);
}
int u = W<int>().m(1) + W<long>().m(1);
