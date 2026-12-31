namespace legacy { struct S { union { int i; long l; }; int g() { return i; } }; }
int main() { legacy::S s; s.i = 4; return s.g(); }
