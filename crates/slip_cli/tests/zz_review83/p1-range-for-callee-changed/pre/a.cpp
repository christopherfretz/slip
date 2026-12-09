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
namespace outer {
struct Val {
  template <class T, class = kit::enable_if_t<sizeof(T) == 1>> Val(const T &) {}
};
inline bool operator!=(const Val &, const Val &) { return false; }
inline bool operator!=(lib::It<int> &a, lib::It<int> &b) { return a.i < 2 && a.i != b.i; }
// The same failed alias in both images, as JSON.h's other constructors give it.
template <class T, class = kit::enable_if_t<sizeof(T) == 1>> int one(T) { return 1; }
inline int one(...) { return 0; }
inline int none = one(2);
namespace legacy {
int sum(const lib::Box &b) { int n = 0; for (int x : b) n += x; return n + 4; }
}
}
int main() { return outer::legacy::sum(lib::Box{}); }
