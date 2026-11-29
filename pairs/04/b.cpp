int g(int);
template <class T> void f(T) noexcept(sizeof(T) == 8) { g(1); }
