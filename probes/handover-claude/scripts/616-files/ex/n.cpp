struct Z { ~Z() noexcept(false) { } };
int g() { struct L { Z z; ~L() = default; }; return __is_nothrow_destructible(L) ? 1 : 2; }
int h() { struct L { Z z; ~L() = default; }; return noexcept(((L*)0)->~L()) ? 1 : 2; }
static_assert(sizeof(char[g() ? 1 : 1]));
