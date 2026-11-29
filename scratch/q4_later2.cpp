namespace N {
template<class T> constexpr int peek(const T&, int = 0);
template<class V> class S {
  static constexpr int secret = 7;
#ifdef B
  template<class T> friend constexpr int N::peek(const T&);
#else
  template<class T> friend constexpr int peek(const T&);
#endif
};
template<class T> constexpr int peek(const T&) { if constexpr (requires { S<T>::secret; }) return 1; else return 0; }
}
static_assert(N::peek(1) == 1);
int main() {}
