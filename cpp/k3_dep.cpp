template <class T> using U = __typeof_unqual__(T);
// using-declaration nns
template <class V> struct Bs { static constexpr int foo = __is_same(V, int); };
template <class T> struct DB : Bs<T>, Bs<int> { using Bs<U<T>>::foo; };
template <class T> struct DA : Bs<T>, Bs<int> { using Bs<T>::foo; };
static_assert(DB<const int>::foo == 1 && DA<const int>::foo == 0);
// deduction guide
template <class T> struct S { template <class V> S(V *); };
template <class T> S(T *) -> S<U<T>>;
const int *cp = nullptr;
static_assert(__is_same(decltype(S(cp)), S<int>));
template <class T> struct S2 { template <class V> S2(V *); };
template <class T> S2(T *) -> S2<T>;
static_assert(__is_same(decltype(S2(cp)), S2<const int>));
// lambda init capture in a signature
template <class T> auto lb(T t) -> decltype([x = static_cast<U<T>>(t)] { return __is_same(decltype(x), int); }) ;
// lambda init capture in a body
template <class T> int lbody(T t) { auto l = [x = static_cast<U<T>>(t)] { return __is_same(decltype(x), int); }; return l(); }
template <class T> int lbodyA(T t) { auto l = [x = static_cast<T>(t)] { return __is_same(decltype(x), int); }; return l(); }
static_assert(([] { return true; })());
// noexcept
template <class T> void nxB(T) noexcept(__is_same(U<T>, int));
template <class T> void nxA(T) noexcept(__is_same(T, int));
static_assert(noexcept(nxB<const int>(0)) && !noexcept(nxA<const int>(0)));
// fold
template <class... Ts> void fB(_BitInt(8 + (0 + ... + __is_same(U<Ts>, int))));
template <class... Ts> void fA(_BitInt(8 + (0 + ... + __is_same(Ts, int))));
// bit-field
template <class T> struct BF { unsigned m : 1 + __is_same(U<T>, int); };
static_assert(sizeof(BF<const int>) == 4);
// alias template use
template <class V> struct W { static constexpr int k = __is_same(V, int); };
template <class T> using AW = W<U<T>>;
static_assert(AW<const int>::k == 1);
// explicit specialisation in class scope with dependent args
template <class T> struct O { template <class V> struct I { static constexpr int v = 0; }; template <> struct I<U<T>> { static constexpr int v = 1; }; };
static_assert(O<const int>::I<int>::v == 1 && O<const int>::I<const int>::v == 0);
// friend with dependent args
template <class V> struct FrT { static int g(); };
template <class T> class PrivT { static constexpr int k = 1; friend struct FrT<U<T>>; };
template <> int FrT<int>::g() { return PrivT<const int>::k; }
