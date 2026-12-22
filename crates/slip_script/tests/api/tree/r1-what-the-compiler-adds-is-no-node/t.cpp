struct S {
  int m;
  S(int);
  S(const S &) = default;
  int get() { return m; }
};
void take(S s, long l = 7);
template <class T> T twice(T t) { return t + t; }
void g(int (&a)[3]) {
  take(a[0], 'c');
  take(1);
  for (int x : a) twice(x);
  twice(2L);
}
