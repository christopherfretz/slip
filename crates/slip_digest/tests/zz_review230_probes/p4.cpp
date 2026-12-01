extern "C" { struct S4 { friend int p4_fr(S4 *); friend int p4_frdef(S4 *) { return 2; } }; }
int p4_fr(S4 *) { return 1; }
int p4_use() { S4 s; return p4_fr(&s) + p4_frdef(&s); }
