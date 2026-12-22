struct S { virtual void f(); int m; template <class T> void t(T); };
void g() { S().f(); }
