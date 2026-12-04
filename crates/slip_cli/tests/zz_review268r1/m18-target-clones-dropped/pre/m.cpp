namespace legacy { __attribute__((target_clones("avx2","default"))) int a() { return 1; } }
int u() { return legacy::a(); }
