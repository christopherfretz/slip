// Derived from Kiln WP-5118 with the first declaration order. Only the
// first alias owns the default key carrying the original decltype.
template<class T> T &&declval();
template<bool B, class T, class F> struct conditional { using type = T; };
template<class T, class F> struct conditional<false, T, F> { using type = F; };
template<bool B, class T, class F> using conditional_t = typename conditional<B, T, F>::type;
template<class F, class... A> struct invoke_result { using type = decltype(declval<F>()(declval<A>()...)); };
template<class F, class... A> using invoke_result_t = typename invoke_result<F, A...>::type;
template<class T> T as(T);
template<unsigned long N, class T> struct Alt;
template<unsigned long N, class T> using alt_t = typename Alt<N, T>::type;
template<class T> constexpr bool is_lvalue_reference_v = false;

namespace shared {
template<unsigned long N, class V, class AsV = decltype(as(declval<V>())), class Tp = alt_t<N, AsV>>
  using get_t = conditional_t<is_lvalue_reference_v<V>, Tp &, Tp &&>;
template<class F, class... Qs> using visit1_t = invoke_result_t<F, get_t<0, Qs>...>;
template<class G, class... Ws> using visit2_t = invoke_result_t<G, get_t<0, Ws>...>;
template<class F, class... Qs> visit1_t<F, Qs...> visit1(F, Qs...);
template<class G, class... Ws> visit2_t<G, Ws...> visit2(G, Ws...);
}
