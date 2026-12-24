namespace legacy { struct S { S(int = 0) {} }; int g() { S s(); return 7; } }
int main() { return legacy::g(); }
