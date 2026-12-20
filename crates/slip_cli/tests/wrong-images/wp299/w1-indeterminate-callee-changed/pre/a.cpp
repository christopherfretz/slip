namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T, T v> struct constant { static constexpr T value = v; };
template <class T> constexpr bool is_reference_v = false;
template <class T> constexpr bool is_reference_v<T &> = true;
template <class B, class D> constexpr bool is_base_of_v = __is_base_of(B, D);
template <class T> struct del {
  constexpr del() noexcept = default;
  template <class U, class = typename enable_if<__is_convertible(U *, T *)>::type> del(const del<U> &) noexcept {}
};
template <class T> struct nothrow_dc : constant<bool, __is_nothrow_constructible(T)> {};
}
namespace lib {
struct message {
  int n = 0;
  message &operator<<(long v) { n += static_cast<int>(v); return *this; }
  kit::nothrow_dc<kit::del<int>> traits;
};
}
namespace outer {
struct raw_ostream {};
template <class OS, class T>
kit::enable_if_t<!kit::is_reference_v<OS> && kit::is_base_of_v<raw_ostream, OS>, OS &&>
operator<<(OS &&os, const T &) { return static_cast<OS &&>(os); }
inline lib::message &operator<<(lib::message &&m, int v) { m.n += 2 * v; return m; }
namespace legacy {
int use(short v) { return (lib::message() << v).n; }
}
}
int main() { return outer::legacy::use(7); }
