struct O { int m; O(const O &); };
int h(const O &);
int f(O &o) { return h({o}); }
