namespace legacy { namespace detail { inline int d() { return 0; } } inline int m() { return 1; } }
int u() { return legacy::detail::d() + legacy::m(); }
