namespace acme { int m(); } namespace legacy { int compat() { return 0; } } int ua() { return acme::m() + legacy::compat(); }
