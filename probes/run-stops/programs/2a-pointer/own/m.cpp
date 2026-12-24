namespace legacy { struct S { int v = 7; }; }
struct legacy::S *p;
int main() { legacy::S s; p = &s; return p->v; }
