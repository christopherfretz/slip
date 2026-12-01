#define M 0
#pragma push_macro(OWN_S)
#undef M
#define M 1
#pragma pop_macro(OWN_S)
#if !M
int hidden_j1b;
#endif
