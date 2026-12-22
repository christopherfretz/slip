int a;
void take(...);
template <class T>
void g(T t) {
  ::take(t, a, t + 1, [] { return 1; });
}
