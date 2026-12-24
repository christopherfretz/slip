namespace legacy { struct S { int v = 7; }; }
int f(struct legacy::S s) { return s.v; }
int main() { return f({}); }
