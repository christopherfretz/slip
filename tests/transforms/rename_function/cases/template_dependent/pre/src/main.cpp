namespace lib {
struct length { int v; };
int scale(length l) { return l.v * 5; }
}  // namespace lib
template <class T>
int measure(T t) { return scale(t); }
int main() { return measure(lib::length{2}) == 10 ? 0 : 1; }
