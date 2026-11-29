namespace N {
template<class T> int peek(const T &);
int g(int);
template<class V> struct S {
  template<class T> friend int N::peek(T *);
  friend int N::g(long);
};
}
