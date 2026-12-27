enum { kw_alpha, kw_beta, kw_ };
#define TWO(N, M) kw_##N##M
int a = TWO(al, pha);
int b = TWO(beta, );
int c = TWO(, );
int d = TWO(, beta);
#define ARG(N, M) N##M
int e = ARG(kw_al, pha);
int f = ARG(kw_, );
#define ONLY(N) kw_##N
int g = ONLY();
