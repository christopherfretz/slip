namespace acme { enum E : int; }
enum acme::E : int { A = 3 };
int u() { return legacy::A; }
int main() { return u(); }
