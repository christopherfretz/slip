void sink(int);

template <int N>
void t() {
  sink(N);
  sink(N + 1);
}

template <class T>
void u() {
  sink(static_cast<int>(sizeof(T)));
  sink(static_cast<int>(alignof(T)));
}

void use() {
  t<5>();
  u<double>();
}
