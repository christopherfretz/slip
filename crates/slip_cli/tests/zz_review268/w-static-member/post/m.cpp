namespace acme { struct S { static int sm; }; int S::sm = 4; }
int *p = &acme::S::sm;
