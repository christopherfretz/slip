namespace legacy {
void retained();
int mover() { return 1; }
}

#define CHECK(EXPR) do { if (!(EXPR)) legacy::retained(); } while (false)

void use() { CHECK(legacy::mover()); }
