09 §6.2 R9: when a dependent call would be qualified (`legacy::helper`),
but a recorded instantiation (`call<ext::Ext>`) selected an ADL callee
(`ext::helper`) outside the definition's found set, qualifying would turn off ADL
and lose that callee, so R9 refuses `dependent_adl`.
Pre-image: read-only `legacy::helper(Dep)` and `ext::helper(Ext)`; moving `call(T)`.
Expected refusal: `refuse(dependent_adl)` at `a.cpp:5:10` pinning `legacy::call`.
Wrong edit: qualifying `legacy::helper(x)` fails to compile `call(ext::Ext{2})`.
