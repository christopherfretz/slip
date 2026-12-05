namespace n { struct S {}; }
template <class T, class U = void> struct PC { static constexpr int v = 0; };
template <class T> struct PC<const T, n::S> { static constexpr int v = 1; };
static_assert(PC<const _BitInt(8), n::S>::v == 1, "selected");
