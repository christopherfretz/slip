#define M 0
int (OWN_P);
#undef M
#define M 1
#pragma pop_macro("M")
#if !M
int hidden_u4;
#endif
