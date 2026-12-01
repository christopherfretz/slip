namespace acme { int m(); int compat() { return 0; } } int ub() { return acme::m() + acme::compat(); }
