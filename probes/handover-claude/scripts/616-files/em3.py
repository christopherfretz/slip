import em
u=em.HEAD+'int g() { struct L { M m; ~L() = default; }; return noexcept(static_cast<L *>(nullptr)) ? 1 : 0; }\n'; n=u.replace('static_cast<L *>(nullptr)','static_cast<L *>(nullptr)->~L()'); m=lambda t:t.replace('namespace legacy','namespace acme')
for s in ('c++17','c++20','c++23'): print(em.run('os1',u,m(n),s)); print(em.run('os2',n,m(u),s))
