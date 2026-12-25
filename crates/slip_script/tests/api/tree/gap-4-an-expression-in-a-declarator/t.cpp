constexpr int g(int a) { return a; }
int a[g(1) + 1];
decltype(g(2)) d;
void h() noexcept(g(3) == 3);
