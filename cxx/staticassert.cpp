constexpr bool f = []{ static_assert([]{ static_assert([]{ static_assert(true); return true; }()); return true; }()); return true; }();
