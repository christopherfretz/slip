struct X {
  template <class T> friend class F;
  template <class T> friend T g(T a) { return a; }
};
