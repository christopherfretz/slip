void hit(int);
namespace acme { void hit(int) noexcept; }
template <int N> struct I { static constexpr int n = N; };
