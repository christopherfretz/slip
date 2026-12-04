namespace acme { thread_local int tv = 1; }
int u() { return acme::tv; }
