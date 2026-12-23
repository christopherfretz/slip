namespace legacy { struct A { struct N; }; }
struct legacy::A::N { struct Y *p = nullptr; };
int main() { return legacy::A::N{}.p ? 1 : 0; }
