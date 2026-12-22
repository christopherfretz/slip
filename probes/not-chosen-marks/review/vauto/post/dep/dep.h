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
struct Fwd;
template <bool> struct Sz { char c[1]; }; template <> struct Sz<true> { char c[2]; };
template <class T> auto pick() { return Sz<requires { sizeof(T); }>{}; }
namespace json {
struct Value {
  template <class T, class U = Fwd, int B = sizeof(pick<U>())> Value(T) {}
};
inline raw_ostream &operator<<(raw_ostream &OS, const Value &) { OS.last = 3; return OS; }
} // namespace json
} // namespace llvm
