struct W { operator int() const; };
[[gnu::const]] W w();
[[gnu::const]] int k();
int plain();
int i = k();
long l = k();
int c = w();
int p = plain();
