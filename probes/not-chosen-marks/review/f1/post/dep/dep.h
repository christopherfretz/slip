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
template <int N> struct Flag { friend constexpr int flag(Flag<N>); };
template <int N, int M> struct Writer : enable_if<true, char[M]> { friend constexpr int flag(Flag<N>) { return M; } static constexpr bool ok = true; };
template <int N, int = flag(Flag<N>{})> constexpr int seen(int) { return 1; }
template <int N> constexpr int seen(...) { return 0; }
namespace json {
struct Value {
  template <class T, class = enable_if_t<!Writer<sizeof(T) - 1, 7>::ok>> Value(T) {}
};
inline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }
} // namespace json
} // namespace llvm
