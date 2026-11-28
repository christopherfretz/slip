// std: c++20
constexpr int leaf(int x) { return x + 1; }

template <class T>
constexpr T add1(T x) {
  int base = leaf(0);
  return x + base;
}

template <class T>
struct Box {
  T v;
  constexpr bool operator==(const Box&) const = default;
  static constexpr int tag() { return 1; }
};

void sink(int);
void sink_b(bool);

// Unevaluated operands: add1<int> and defaulted Box<int>::operator== are not
// ODR-used at parse time; constant_value_of instantiates/defines them on demand.
using U1 = decltype(sink(add1(41)));
using U2 = decltype(sink_b(Box<int>{3} == Box<int>{3}));
