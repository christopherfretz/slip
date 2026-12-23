namespace mason { struct ValueInfo { enum Flags { HaveGV = 1, ReadOnly = 2, WriteOnly = 5 }; unsigned f() const { unsigned B = ReadOnly | WriteOnly; return B; } }; }
