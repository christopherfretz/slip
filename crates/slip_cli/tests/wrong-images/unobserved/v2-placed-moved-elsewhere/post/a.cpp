namespace acme { int m(); } namespace legacy { int compat(); } int ua() { return acme::m() + legacy::compat(); }
