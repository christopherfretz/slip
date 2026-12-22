namespace lib {
int scale(int v) { return v * 3; }
}  // namespace lib
template <class T>
T measure(T t) {
  int unit = lib::scale(1);
  return t * unit;
}
int main() { return measure(2) + static_cast<int>(measure(1L)) == 9 ? 0 : 1; }
