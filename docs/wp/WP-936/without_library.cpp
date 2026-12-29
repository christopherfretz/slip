// For the front end alone. -DNS=legacy is the source, -DNS=acme the image.
template <class T> T &&dv() noexcept;
template <bool B, class T = void> struct EnableIf {};
template <class T> struct EnableIf<true, T> { using type = T; };
template <class T> constexpr bool IsRef = false;
template <class T> constexpr bool IsRef<T &> = true;
// A class template, as `std::basic_ostream` is: with a plain class the match is certified.
template <class C> struct Out { Out &operator<<(const void *); };
namespace acme {
struct raw {};
// Dropped, and reached in the image alone: the added delegation.
template <class O, class T>
typename EnableIf<!IsRef<O> && __is_base_of(raw, O), O &&>::type operator<<(O &&, const T &);
}
namespace NS { struct R { const int *p; operator const int *() const { return p; } }; }
struct Stream {
  // A default template argument: as the return type the match is certified.
  template <class T, class = decltype((void)(dv<Out<char> &>() << dv<const T &>()))>
  static void PrintValue(const T &);
};
template <class T, class = void> struct Find;
template <class T> struct Find<T, decltype(Stream::PrintValue(dv<const T &>()))> {};
Find<NS::R> x;
