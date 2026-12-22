template<class T> constexpr int f(T, int x = 1)
    __attribute__((enable_if(x == 1, ""))) { return 1; }
constexpr int f(...) { return 2; }
static_assert(f(0) == 1);
