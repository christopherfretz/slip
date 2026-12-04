namespace legacy { struct S { S(); int x = 1; }; inline S::S() {} }
int u() { legacy::S s; return s.x; }
