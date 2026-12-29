template <int N> struct TB { static int f(); };
template <int N> int g();
TB<1 + 2> v;
int x = TB<3 + 4>::f() + g<5 + 6>();
