namespace kit {
template <class T, T v> struct constant { static constexpr T value = v; };
using true_type = constant<bool, true>;
using false_type = constant<bool, false>;
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class A, class B> struct is_same : false_type {};
template <class A> struct is_same<A, A> : true_type {};
template <class P> struct not_ : constant<bool, !bool(P::value)> {};
template <class... P> struct and_ : constant<bool, (P::value && ...)> {};
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class... P> using Require = enable_if_t<and_<P...>::value>;
template <class T> T &&declval();
template <class T> struct is_unsigned : constant<bool, T(0) < T(-1)> {};
template <class S> using generate_t = decltype(declval<S &>().generate(declval<unsigned *>()));
template <class S, class E, class R, class G = generate_t<S>>
using If_seed_seq_for = Require<not_<is_same<S, E>>, is_unsigned<typename S::result_type>>;
template <class U, U a, U c, U m> class lce {
  template <class S> using If_seed_seq = If_seed_seq_for<S, lce, U>;

public:
  using result_type = U;
  explicit lce(U s) : x(s) {}
  template <class S, class = If_seed_seq<S>> explicit lce(S &q) { seed(q); }
  template <class S> If_seed_seq<S> seed(S &q) { x = q.v % m; }
  U operator()() { return x = (a * x + c) % m; }

private:
  U x;
};
template <class T> constexpr bool empty_v() { return __is_empty(T); }
template <class T> struct is_empty { static constexpr bool value = empty_v<T>(); };
template <unsigned I, class H, bool = is_empty<H>::value> struct Head_base { H head; };
struct seed_seq {
  using result_type = unsigned;
  unsigned v;
  void generate(unsigned *p) { *p = v; }
};
} // namespace kit

namespace legacy {
inline unsigned draw(unsigned seed) {
  kit::seed_seq seq{seed};
  kit::lce<unsigned, 40014u, 0u, 2147483563u> engine(seq);
  kit::Head_base<0, unsigned> h{engine()};
  return h.head & 1u;
}
} // namespace legacy

int main() { return static_cast<int>(legacy::draw(7)); }
