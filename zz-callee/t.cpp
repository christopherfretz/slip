struct P { int v; bool operator==(const P&) const = default; int operator<=>(const P&) const; };
struct Q { int v; };
bool operator==(const Q&, int);
struct Ptr { Q* q; Q* operator->() const { return q; } Q& operator*() const { return *q; } };
bool t1(P a, P b) { return a != b; }
bool t2(P a, P b) { return a < b; }
bool t3(Q q) { return 1 == q; }
bool t4(Q q) { return q != 1; }
int t5(Ptr p) { return p->v + (*p).v; }
bool t6(P a, P b) { return a > b; }
struct R { R& operator!=(const R&); bool operator==(const R&) const; };
void t7(R a, R b) { a != b; }
int f(int);
void t8(int k) { if (int x = f(k)) { (void)x; } }
