namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> struct is_reference { static constexpr bool value = false; };
template <class T> struct is_reference<T &> { static constexpr bool value = true; };
}
namespace lib {
struct stream {
  int n = 0;
  stream &operator<<(long v) { n += static_cast<int>(v); return *this; }
};
}
namespace outer {
template <class OS, class T>
typename kit::enable_if<!kit::is_reference<OS>::value, OS &&>::type operator<<(OS &&os, const T &) {
  os.n += 100;
  return static_cast<OS &&>(os);
}
inline lib::stream &operator<<(lib::stream &os, int v) { os.n += 2 * v; return os; }
namespace legacy {
template <class T> int use(lib::stream &o, T) { o << static_cast<short>(7); return o.n; }
}
}
int main() { lib::stream s; return outer::legacy::use(s, 0); }
