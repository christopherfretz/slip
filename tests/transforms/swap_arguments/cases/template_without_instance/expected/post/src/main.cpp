namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
template <class T>
bool never(T) {
  return lib::greater(2, 1);
}
int main() { return lib::greater(2, 1) ? 0 : 1; }
