namespace old::detail { template <class T> int take(T &) { return 1; } }
int check(const char*,int,int);
#define INNER(v, m) check(#v, v, m)
#define OUTER(e, m) INNER(old::detail::take(e), m)
