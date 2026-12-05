namespace legacy { int compat() { return 0; } int m(); } int ub() { return legacy::compat() + legacy::m(); }
