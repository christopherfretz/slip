namespace legacy { namespace detail { int s() { return 0; } int t() { return 2; } } int m() { return 1; } } int u() { return legacy::detail::s() + legacy::detail::t() + legacy::m(); }
