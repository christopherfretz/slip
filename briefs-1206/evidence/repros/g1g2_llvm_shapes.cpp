// G1 (rejected function-template deductions, WP-4530 misses) and G2 (rejected
// class-template partial-specialization matches), in the shapes that carry
// all of LLVM lib/Support's spec-misses (libstdc++ 14 / LLVM 19 headers).
// Self-contained; every candidate below is rejected for some call, and every
// rejection that reached a dependent lookup notes a spec-miss on the rejected
// template. WP-4670 (failed-attempt keys) is designed to turn each into a
// committed Failed/Rejected key + caller delegation, leaving no spec-miss.
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> struct is_int { static constexpr bool value = false; };
template <> struct is_int<int> { static constexpr bool value = true; };
template <class T> struct rr { using type = T; };
template <class T> struct rr<T &> { using type = T; };
template <class...> using void_t = void;

// G1a: SFINAE in the return type (llvm::operator<< raw_ostream.h:426,
// std::__copy_move_a2).
template <class T> enable_if_t<is_int<T>::value, int> ret(T) { return 0; }
long ret(...) { return 0; }
// G1b: SFINAE in a defaulted function parameter (llvm::function_ref ctor).
template <class T> int par(T, enable_if_t<is_int<T>::value> * = nullptr) { return 0; }
long par(...) { return 0; }
// G1c: SFINAE in a default template argument (std::error_code(E), pair's
// constrained constructors, optional<T>(U&&)).
template <class T, class = enable_if_t<is_int<T>::value>> int dta(T) { return 0; }
long dta(...) { return 0; }
// G1d: substitution succeeds, candidate then rejected (std::forward).
template <class T> T &&fwd(typename rr<T>::type &t) { return static_cast<T &&>(t); }
template <class T> T &&fwd(typename rr<T>::type &&t) { return static_cast<T &&>(t); }
// G1e: trailing decltype (std::end(C&) -> decltype(c.end())).
template <class C> auto end_(C &c) -> decltype(c.end()) { return c.end(); }
template <class T, int N> T *end_(T (&a)[N]) { return a + N; }

// G2a: partial with an enable_if second argument (DenseMapInfo<Enum,...>,
// format_provider<T, enable_if_t<...>>).
template <class T, class = void> struct Info { static constexpr int v = 0; };
template <class T> struct Info<T, enable_if_t<is_int<T>::value>> { static constexpr int v = 1; };
// G2b: void_t detection partial (std::__has_esft_base, llvm::detail::detector).
template <class T, class = void> struct HasX { static constexpr bool v = false; };
template <class T> struct HasX<T, void_t<typename T::X>> { static constexpr bool v = true; };

struct A {};
int use() {
  double d = 0;
  int arr[2] = {};
  ret(d); par(d); dta(d);
  fwd<double &>(d);
  end_(arr);
  return Info<double>::v + HasX<A>::v;
}
