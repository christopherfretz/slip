namespace legacy { namespace detail { int f() { return 1; } } }
int u() { return legacy::detail::f(); }
