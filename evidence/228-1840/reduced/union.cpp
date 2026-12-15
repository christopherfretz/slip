struct W { struct { int as; }; union { int bs; }; };
int ua() { return W{}.as + W{}.bs; }
