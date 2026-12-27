template <class T> inline constexpr bool is_ref_v = __is_reference(T);
template <class B, class D> inline constexpr bool is_base_of_v = __is_base_of(B, D);
template <bool, class T> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool, class A, class B> struct pick { using type = A; };
template <class A, class B> struct pick<false, A, B> { using type = B; };
struct no {};
template <class... T> struct all { static constexpr bool value = true; };
struct raw_ostream {};
template <class O, class T> typename enable_if<!is_ref_v<O> && is_base_of_v<raw_ostream, O>, O &&>::type operator<<(O &&, const T &);
template <class T> struct Box { template <class U> static constexpr bool can() { return __is_assignable(T &, U); } Box &operator=(typename pick<can<const T &>(), const Box &, const no &>::type); };
struct SD { struct A { Box<int> t; }; }; struct DB : SD {};
inline const SD &operator<<(const SD &d, const char *) { return d; }
void f(const DB &d) { d << "x"; }
