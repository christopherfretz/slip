namespace acme { inline int j() { return 8; } inline int (*jq())() { return &j; } }
int h() { return acme::jq()(); }
