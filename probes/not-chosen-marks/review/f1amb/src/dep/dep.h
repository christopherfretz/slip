#pragma once
namespace llvm {
struct raw_ostream {
  int last = 0;
  raw_ostream &operator<<(char C) { last = 1; return *this; }
  raw_ostream &operator<<(unsigned char C) { last = 2; return *this; }
};
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> inline constexpr bool is_small = sizeof(T) < 8;
template <class W> struct Tag {};
template <int M> struct Writer { friend constexpr int flag(Tag<Writer>, long) { return 2; } static constexpr bool ok = true; };
constexpr int flag(Tag<Writer<7>>, char) { return 1; }
template <class W, int = flag(Tag<W>{}, 0)> constexpr int seen(int) { return 1; }
template <class W> constexpr int seen(...) { return 0; }
namespace json {
struct Value {
  template <class T, class = enable_if_t<Writer<sizeof(T) + 6>::ok>> Value(T) {}
};
inline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }
} // namespace json
} // namespace llvm
