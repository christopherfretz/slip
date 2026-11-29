namespace N {
inline namespace I { template<class T> int peek(const T&) { return 1; } }
template<class T> int peek(const T&) { return 2; }
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T&);
#else
  template<class T> friend int peek(const T&);
#endif
};
}
int main() {}
