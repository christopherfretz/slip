// std: c++23
struct X {
  template <class T> int g(this X);
  template <class T> int h();
};
int f(X x) {
  x.h<int>();
  x.g<int>();
  (x.g<int>)();
  x.template g<int>();
  return 0;
}
