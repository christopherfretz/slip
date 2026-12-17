template <bool B> struct bool_constant { static constexpr bool value = B; };
template <class F, class T> struct is_convertible : bool_constant<__is_convertible(F, T)> {};
template <class A, class B> struct is_same : bool_constant<false> {};
template <class A> struct is_same<A, A> : bool_constant<true> {};
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <class T> T &&declval();
template <class T> struct remove_ref { using type = T; };
template <class T> struct remove_ref<T &> { using type = T; };

#include <string>
using Str = std::string;
struct Meta { int d; };

template <class F> struct ref;
template <class R> struct ref<R()> {
  template <class C>
  ref(C &&c,
      typename enable_if<!is_same<typename remove_ref<C>::type, ref>::value>::type * = nullptr,
      typename enable_if<is_convertible<decltype(declval<C>()()), R>::value>::type * = nullptr) {}
  Str operator()() const;
};

namespace a {
int begin(ref<Str()>);
} // namespace a

namespace b {
int begin(ref<Meta()>) { return 1; }
} // namespace b

int use(ref<Str()> d) { return a::begin(d); }
