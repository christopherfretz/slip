namespace legacy { struct S; }
struct legacy::S { int v = 7; };
int main() { return legacy::S{}.v; }
