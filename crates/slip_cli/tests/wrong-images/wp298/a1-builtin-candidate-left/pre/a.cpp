namespace kit {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class E> struct is_mask { static constexpr bool value = false; };
}
namespace outer {
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator~(E);
template <class E, class = typename kit::enable_if<kit::is_mask<E>::value>::type> E operator|(E, E);
namespace legacy {
struct S { enum { A = 1, B = 2 }; unsigned bits;
  void set(bool b) { bits = (bits & ~A) | (b * B); } };
int both() { return S::A | S::B; }
} }
int main() { outer::legacy::S s{7}; s.set(true); return static_cast<int>(s.bits) + outer::legacy::both(); }
