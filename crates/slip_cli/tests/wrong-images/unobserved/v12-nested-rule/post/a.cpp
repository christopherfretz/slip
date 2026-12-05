namespace acme { namespace impl { int s() { return 0; } int t() { return 2; } } int m() { return 1; } } int u() { return acme::impl::s() + acme::impl::t() + acme::m(); }
