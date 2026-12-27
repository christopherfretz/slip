struct Z { ~Z() noexcept(false) { } };
constexpr int g() { struct L { Z z; ~L() = default; }; return __is_nothrow_destructible(L) ? 1 : 2; }
static_assert(g() == 2);
