template<class T> T &&value();
template<unsigned long N, class T> struct Alt;
template<unsigned long N, class T> using alt_t = typename Alt<N, T>::type;
template<class F, class... A> struct Result { using type = decltype(value<F>()(value<A>()...)); };
template<class F, class... A> using result_t = typename Result<F, A...>::type;
template<class T> T as(T);
template<unsigned long N, class V, class A = decltype(as(value<V>())), class T = alt_t<N, A>>
using get_t = T;
constexpr int first = 0;
template<class F, class... Vs> using visit_t = result_t<F, get_t<first, Vs>...>;
template<class F, class... Vs> visit_t<F, Vs...> visit(F, Vs...);
