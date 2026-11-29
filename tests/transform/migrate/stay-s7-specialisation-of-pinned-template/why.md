09 §4 S7, §5.1 M4, §6.2 R4: explicit specialisations, partial specialisations,
and deduction guides of an owned template stay iff the primary template stays.
Pre-image: `legacy::Box` is pinned by policy (S3); `Mover` moves; `Box` has a
deduction guide, an explicit specialisation `Box<Mover>`, and a partial
specialisation `Box<T *>`.
Post-image: `Box` and its guide stay at the top (M4), `Mover` moves to `acme`,
and both specialisations stay as a run at the end (M4) with `Box<acme::Mover>`.
Wrong edit: moving `Box<Mover>` into `acme` fails to compile.
