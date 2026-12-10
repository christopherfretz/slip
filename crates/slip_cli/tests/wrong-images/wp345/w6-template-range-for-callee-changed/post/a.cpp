namespace kit {
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
}
namespace lib {
template <class K> struct It {
  int i;
  It &operator++() { ++i; return *this; }
  int operator*() const { return i; }
  bool operator!=(const It &o) const { return i != o.i; }
};
struct Box {
  It<int> begin() const { return {0}; }
  It<int> end() const { return {3}; }
};
}
namespace acme {
template <class K, class = kit::enable_if_t<sizeof(K) == 1>>
bool operator!=(lib::It<K> &, const lib::It<K> &) { return false; }
inline bool operator!=(lib::It<int> &a, const lib::It<int> &b) { return a.i + 1 < b.i; }
}
namespace app {
template <class R> int sum(const R &b) { int n = 0; for (int x : b) n += x; return n + 4; }
}
int main() { return app::sum(lib::Box{}); }
