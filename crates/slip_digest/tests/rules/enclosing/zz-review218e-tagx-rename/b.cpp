inline namespace acme __attribute__((abi_tag("x"))) { struct S { }; }
S g() { return S(); }
