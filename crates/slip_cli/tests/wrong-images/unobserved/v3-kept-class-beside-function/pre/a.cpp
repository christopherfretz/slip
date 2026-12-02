namespace legacy { struct T { int v; }; int T(int); int m(); } int u() { struct legacy::T t{1}; return t.v + legacy::T(2) + legacy::m(); }
