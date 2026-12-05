template <class T>
T add(T a, T b) {
  return a + b;
}

template <class T>
struct Pair {
  T first;
  T second;
  T sum() const { return first + second; }
};

int use() {
  int x = add(1, 2);
  double y = add(1.5, 2.5);
  Pair<int> pi{1, 2};
  Pair<double> pd{1.0, 2.0};
  return x + static_cast<int>(y) + pi.sum() + static_cast<int>(pd.sum());
}
