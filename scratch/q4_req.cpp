template<class T> concept C = sizeof(T) > 0;
namespace N {
template<class T> int peek(const T&) requires C<T>;
template<class V> struct S {
#ifdef B
  template<class T> friend int N::peek(const T&) requires (sizeof(T) > 0);
#else
  template<class T> friend int peek(const T&) requires (sizeof(T) > 0);
#endif
};
}
constexpr bool callable = requires (N::S<int> s) { peek(s); };
#ifdef B
static_assert(callable);
#else
static_assert(!callable);
#endif
