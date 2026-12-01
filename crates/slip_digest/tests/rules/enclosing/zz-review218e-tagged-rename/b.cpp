inline namespace acme __attribute__((abi_tag("acme"))) { struct S { }; }
S g() { return S(); }
