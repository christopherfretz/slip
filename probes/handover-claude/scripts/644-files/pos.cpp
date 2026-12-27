namespace legacy {
struct S {};
inline int g(S) { return 7; }
using I = int;
template <class T> int w(T, long) { return 7; }
void local(int n) { int a[n]; (void)a; }
void call() { int a[g(S())]; (void)sizeof(a); }
void size_of(int n) { (void)sizeof(int[g(S()) + n]); }
void pointer(int n) { int b[9]; auto p = (I (*)[n])b; I (*q)[g(S())] = nullptr; (void)p; (void)q; }
void ref(int n) { int a[n]; int (&r)[n] = a; (void)r; }
void tdef() { typedef I A[g(S())]; using B = I[g(S())]; A x; A y; B z; (void)x; (void)y; (void)z; }
void multi(int n) { I a[n][3][g(S())]; (void)a; }
void param(int n, I a[g(S())], I (*b)[n]) { (void)a; (void)b; }
void proto(int n, I (*b)[n]);
template <class T> int tmpl(T t) { T a[w(t, 0)]; typedef T A[w(t, 0)]; return sizeof(a) + sizeof(A); }
int use = tmpl(S());
void lam(int n) { int a[n]; auto l = [&] { return sizeof(a); }; (void)l; }
void rng(int n) { int a[n]; for (int &x : a) x = 0; }
void ty(int n) { int a[n]; __typeof__(a) b; (void)b; }
void nw(int n) { delete[] new I[n][2]; }
void dep(unsigned long n) { using A = int[n]; }
void nonconst() { const int k = g(S()); int a[k]; (void)a; }
}
