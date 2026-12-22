struct O { O(int, int); };
struct P { O o; };
#define ID(...) __VA_ARGS__
P a = {.o = {1, 2}};
P b{.o{1, 2}};
P c = {.o = /* why */ {1, 2}};
P d = {.o = ID({1, 2})};
ID(P e = {.o = {1, 2}};)
P f = {o: {1, 2}};
