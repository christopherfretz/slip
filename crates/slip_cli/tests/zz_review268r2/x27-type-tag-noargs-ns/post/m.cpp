namespace acme __attribute__((type_tag_for_datatype)) { int a() { return 1; } }
int u() { return acme::a(); }
