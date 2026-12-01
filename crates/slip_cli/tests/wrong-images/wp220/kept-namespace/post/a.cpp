namespace acme { namespace detail { inline int d() { return 0; } } inline int m() { return 1; } }
int u() { return acme::detail::d() + acme::m(); }
