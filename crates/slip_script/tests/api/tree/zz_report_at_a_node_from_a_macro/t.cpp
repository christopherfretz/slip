#define BODY { return 1; }
#define PURE [[nodiscard]]
int f() BODY
PURE int g();
