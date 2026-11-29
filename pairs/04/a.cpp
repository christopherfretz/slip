int g(int);
template <class T> void f(T) noexcept(sizeof(T) == 4) { g(1); }
