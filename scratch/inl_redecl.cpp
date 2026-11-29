namespace N {
inline namespace I { template<class T> int peek(const T&); }
template<class T> int peek(const T&);
int g() { return peek(1); }
}
