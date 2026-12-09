template <typename T> void f(T) {}
void (*p)(int) = f<int>;
