struct CP { operator const int*() const { return nullptr; } };
struct CI { operator int() const { return 1; } };
template <class T> struct K {
  static_assert(sizeof(T{}[0]) == sizeof(int));
  int arr[sizeof(T{}[0])];
  int bf : sizeof(T{}[0]);
  enum { z = sizeof(T{}[0]) };
  alignas(sizeof(T{}[0])) int al;
  int h() noexcept(noexcept(T{}[0])) { return 0; }
  explicit(sizeof(T{}[0]) == 4) K(int) {}
  K() = default;
  template <int N = sizeof(T{}[0])> int m() { return N; }
  using U = decltype(T{}[0]);
};
K<CP> k1;
int u1 = sizeof(K<CP>::U) + K<CP>::z;
template <class T> constexpr int vt = sizeof(T{}[0]);
int v1 = vt<CP>;
template <class T> requires (sizeof(T{}[0]) == 4) void rq(T) {}
void call_rq() { rq(CP{}); }
