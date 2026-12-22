struct Pt { int x, y; };
struct Up { Pt p; };
Pt make();
Up up = {.p = make(), .p.y = 3};
