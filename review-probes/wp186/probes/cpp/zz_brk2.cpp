#include <cstdio>
__attribute__((noinline)) int pre(int x){ int r=0; for (int i=0;i<1;++i){ do { ({ if (x) break; 0; }); r += 1; } while (false); r += 10; } return r; }
__attribute__((noinline)) int post(int x){ int r=0; for (int i=0;i<1;++i){ { ({ if (x) break; 0; }); r += 1; } r += 10; } return r; }
int main(){ std::printf("pre=%d post=%d\n", pre(1), post(1)); }
