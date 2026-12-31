namespace legacy { template <auto F> int q() { return F(); } inline constexpr auto l = [] { return 7; }; inline int g() { return q<l>(); } }
int main() { return legacy::g(); }
