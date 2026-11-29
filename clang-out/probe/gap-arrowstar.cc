struct S { int m; }; int S::*pm = &S::m; S s; S* ps = &s; int v = ps->
/*INS*/
*pm;
