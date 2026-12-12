# Group 11: a directive refused for its visibility

Rule: `--from legacy --to acme`, policy `stay legacy::sys::k()`.

The directive reaches the mover `f`, and `legacy::sys` keeps a stayer declared
after it, so the plan refuses the directive (`directive_visibility_unknown`,
`UdirEdit::RefuseVisibility`) and pins what it reaches. The directive is not
edited.

Seen (frozen head): besides that refusal, `f` and `legacy::f` refused
`projection_directive_edit`: Slip refused the unit's projection for an edit
that writes nothing.

Expected, and seen once Slip passes it as no input: only the
`directive_visibility_unknown` site in round 1 (the directive as written is
the projection's own input); round 2 `refusal_free` with `f` pinned.
