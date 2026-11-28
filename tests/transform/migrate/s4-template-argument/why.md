09 §4 S4: ADL associates classes appearing as template arguments of a
parameter type; owned `legacy::hash_value(const other::Box<Dep>&)` therefore stays
in `legacy` with read-only `legacy::Dep`.
Pre-image: `other::Box<T>` outside root, read-only `legacy::Dep`; owned
`legacy::hash_value(const other::Box<Dep>&)` and `legacy::other()`; global ADL call.
Post-image: `hash_value` stays in `legacy` (M4), `other()` moves to `acme`, and
`hash_value(b)` still equals 13. Wrong edit: moving `hash_value` breaks ADL.
