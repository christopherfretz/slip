namespace legacy { struct A; }
struct legacy::A { struct Y *p; int v = 7; };
int main() { return legacy::A{}.v; }
