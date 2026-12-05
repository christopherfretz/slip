namespace acme { namespace detail { int f() { return 1; } } }
int u() { return acme::detail::f(); }
