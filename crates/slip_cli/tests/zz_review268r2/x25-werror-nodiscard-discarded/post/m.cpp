namespace acme { [[nodiscard]] int a() { return 1; } }
int u() { acme::a(); return 0; }
