namespace N {
inline namespace I { template<class T> int peek(const T&); }
template<class T> int peek(const T&);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
#ifdef DEF_I
template<class T> int I::peek(const T&) { return S<int>::secret; }
#else
template<class T> int N::peek(const T&) { return S<int>::secret; }
#endif
}
int main() {
#ifdef DEF_I
return N::I::peek(1);
#else
int (*p)(const int&) = &N::peek<int>; return p(1);
#endif
}
