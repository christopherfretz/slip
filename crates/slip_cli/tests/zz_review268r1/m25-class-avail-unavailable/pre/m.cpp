namespace legacy { struct S { int x; }; }
int u() { legacy::S s{1}; return s.x; }
