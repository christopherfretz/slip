struct D {
  int i = 1;
  ~D();
};
template <class T> struct X { static D m; };
template <class T> D X<T>::m;
int u() { return X<int>::m.i; }
