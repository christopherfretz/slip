int fresh(long);
template<class T> struct S { S(T, int x = fresh(T{})) {} };
int use() { S s(1); return 0; }
