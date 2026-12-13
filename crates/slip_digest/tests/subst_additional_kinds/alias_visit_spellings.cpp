// Reduced from Kiln WP-5118. The explicit argument and the decltype default
// are both present in the definition-time alias substitution.
template<class T> T &&declval();
template<bool B, class T, class F> struct conditional { using type = T; };
template<class T, class F> struct conditional<false, T, F> { using type = F; };
template<bool B, class T, class F> using conditional_t = typename conditional<B, T, F>::type;
template<class T> struct remove_reference { using type = T; };
template<class T> struct remove_reference<T &> { using type = T; };
template<class T> struct remove_reference<T &&> { using type = T; };
template<class T> using remove_reference_t = typename remove_reference<T>::type;
template<class T> constexpr bool is_lvalue_reference_v = false;
template<class T> constexpr bool is_lvalue_reference_v<T &> = true;
template<class F, class... A> struct invoke_result { using type = decltype(declval<F>()(declval<A>()...)); };
template<class F, class... A> using invoke_result_t = typename invoke_result<F, A...>::type;

template<unsigned long N, class T> struct Alt;
template<unsigned long N, class T> using alt_t = typename Alt<N, T>::type;
namespace left { template<class T> T as(T); }
namespace right { template<class T> T as(T); }
using left::as;
constexpr unsigned long first = 0;
constexpr unsigned long second = 0;
template<unsigned long N, class V, class AsV = decltype(as(declval<V>())),
         class Tp = alt_t<N, remove_reference_t<AsV>>>
  using get_t = conditional_t<is_lvalue_reference_v<V>, Tp &, Tp &&>;
template<class F, class... Vs> using visit_t = invoke_result_t<F, get_t<first, Vs>...>;
template<class F, class... Vs> visit_t<F, Vs...> visit(F, Vs...);

template<class... T> struct Var {};
template<class T, class... R> struct Alt<0, Var<T, R...>> { using type = T; };
struct Fn { int operator()(int &) const; int operator()(int &&) const; };
Var<int, double> v;
using R = decltype(visit(Fn{}, v));
using W = visit_t<Fn, Var<int, double> &>;
