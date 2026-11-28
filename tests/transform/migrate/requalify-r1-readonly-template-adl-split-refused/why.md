09 §6.2 R1, §11.3, §20 (WP-178 ruling 1): a read-only dependency template
`dep::call<T>` instantiated with moving owned `legacy::Mine` calls read-only
`legacy::hook` by ADL alone; moving `Mine` splits the call in a read-only file.
Pre-image: read-only `legacy::hook<T>` (S1, stays) and `dep::call<T>`; owned
`legacy::Mine`; `dep::call(legacy::Mine{7}) == 7`.
Expected refusal: `refuse(not_owned)` at `dep/dep.h:11:10` pinning
`legacy::Mine` (the ADL pin set of §11.3; `hook` already stays).
Wrong edit: moving `Mine` to `acme` breaks ADL inside `dep::call<acme::Mine>`.
