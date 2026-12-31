namespace legacy { enum E { a = 4 }; using enum E; int f() { return int(a); } }
int main() { return static_cast<int>(legacy::f()); }
