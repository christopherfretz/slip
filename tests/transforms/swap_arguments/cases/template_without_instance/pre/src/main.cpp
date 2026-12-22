namespace lib {
inline bool less(int a, int b) { return a < b; }
inline bool greater(int a, int b) { return a > b; }
}  // namespace lib
template <class T>
bool never(T) {
  return lib::less(1, 2);
}
int main() { return lib::less(1, 2) ? 0 : 1; }
