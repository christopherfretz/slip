template <class T> T dv();
struct S { int size; };
template <class T, class = void> struct has_size { static constexpr bool v = false; };
template <class T> struct has_size<T, decltype((void)(*dv<T *>()).size)> { static constexpr bool v = true; };
int main() { return has_size<S>::v + has_size<int>::v; }
