namespace acme { struct S; int f(S); struct S { friend int ::acme::f(S) { return 1; } }; }
int main() { return 0; }
