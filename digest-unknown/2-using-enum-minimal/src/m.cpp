namespace legacy { enum class E { a = 4 }; using enum E; }
int main() { return int(legacy::a); }
