namespace legacy { enum E { e = 7 }; }
int f(enum legacy::E x) { return x; }
int main() { return f(legacy::e); }
