namespace acme { int compat() { return 0; } int m(); } int ub() { return acme::compat() + acme::m(); }
