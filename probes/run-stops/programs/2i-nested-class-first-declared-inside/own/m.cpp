namespace legacy { struct A { struct B; }; }
struct legacy::A::B { struct Y *p; int v = 7; };
int main() { return legacy::A::B{}.v; }
