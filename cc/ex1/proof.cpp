template <class U> void f(U);
#ifdef B
void f(int);
#endif
template <void (*p)(int)> int ei() { return 0; }
template int ei<f>();
template <void (*p)(int)> constexpr bool is_tmpl_spec = (p == &f<int>);
#ifdef B
static_assert(!is_tmpl_spec<f>);
#else
static_assert(is_tmpl_spec<f>);
#endif
