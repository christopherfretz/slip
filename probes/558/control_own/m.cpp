namespace legacy { enum F { a = 4 }; }
int f() { using namespace legacy; return a; }
int main() { return f(); }
