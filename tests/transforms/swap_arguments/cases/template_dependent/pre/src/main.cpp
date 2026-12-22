namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
template <int Low>
bool above(int v) {
  return lib::less(Low, v);
}
int main() { return above<1>(2) && above<3>(4) && !above<5>(5) ? 0 : 1; }
