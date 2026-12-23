# What differs between the two images, in needs of instantiated variables

One line per program: which need the image adds, moves or exchanges, and through what. "Gap" is the
place between two ordinary variables that are initialized at start-up. `X`, `Y`, `N` are the variables
initialized at start-up; `vt`, `vp`, `wt`, `ct`, `zt` are constant variables whose initializers need them.

"Log" is a list per unit of every need of an instantiated variable, in the order the front end meets
them, with the place, the kind, and the body or variable it comes from, compared for equality. The last
column says what the log must hold for the two images to differ in it.

## The four holes

| program | difference | only seen with |
|---|---|---|
| `unsure_after_late` | the need of `X<int>` in a generic lambda in `w` moves over the variable `c`; the need in the body of `g<int>` (named in `y`) stays | the gap: the order of the needs is equal |
| `mix_const_plain` | the direct needs of `X<int>` and `Y<long>` are exchanged in one gap | the order of the needs, not of the definitions |
| `mix_sa_plain` | the need of `X<int>` in a `static_assert` moves over the direct need of `Y<long>` | the order of the needs |
| `mix_vt_plain` | the need of `vt<int>`, whose initializer needs `X<int>`, moves over the direct need of `Y<long>` | the order of the needs, with those of constant variables |
| `rounds_const`, `rounds_plain` | a dropped candidate names the inner function; its body, and the need in it, now comes before the other body | the order of the needs at the end of the unit |
| `queue_constexpr_added`, `queue_variable_added` | a dropped candidate names a function whose body has a direct need of the variable; that body was the last in the queue, and its need, a second one, is now the first | needs after the first, or the body that has the need |
| `queue_constexpr_moved`, `queue_variable_moved` | the use of a function whose body needs the variable moves in one gap; the need in the body, a second one, moves over that of the other variable | needs after the first |
| `queue_root_only` | a dropped candidate names the function that the initializer of `vp` calls; no need is added or moved, the body is only queued by another need | **what queued the body** |
| `nondep_gcc_moves` | the direct needs of `X<int>` and `X<long>` are exchanged; a need of `X<int>` in a template that nothing instantiates stays before both | needs after the first |
| `nondep_same_gap` | the need of `X<int>` in a template that nothing instantiates moves over the direct need of `X<long>` | needs in the bodies of uninstantiated templates |

## The 19 wrong programs of `../late`

In the first 13 the image adds a dropped candidate in the gap of the first need.

| program | difference | only seen with |
|---|---|---|
| `same_gap_fn__vt` | added: `vt<int>`, and `X<int>` through its initializer; before: `X<int>` in a function template's body | needs after the first, or the kind |
| `same_gap_mem__vt` | the same; before: in a member function's body | the same |
| `same_gap_ctor__vt` | the same; before: in a constructor's initializer list | the same |
| `same_gap_nondep__vt` | the same; before: in a function template's body, where no argument decides the variable | the same |
| `same_gap_vtbl__vt` | the same; before: in a virtual function's body | the same |
| `same_gap_vdtor__vt` | the same; before: in a virtual destructor's body | the same |
| `same_gap_var_fn__vt` | the same; before: in a function that a variable's initializer calls | the same |
| `same_gap_var_fnptr__vt` | the same; before: in a function that a variable's initializer names | the same |
| `same_gap_fn_var__vt` | the same; before: through a variable that a function template's body names | the same |
| `same_gap_fn_cfn__vt` | the same; before: through a constexpr function that a function template's body calls | the same |
| `same_gap_cfn__X` | added: `X<int>` named in the candidate's constraint; before: through a constexpr call in an ordinary body | the same |
| `same_gap_cfn_ptr__X` | the same; before: through a pointer to a constexpr function | the same |
| `same_gap_cfn__cf` | added: `X<int>` through a constexpr call in the candidate's constraint; before: through the same call in an ordinary body | the same |
| `root_fn__move` | the direct need of `X<int>` moves over the variable `c`; the need in a function template's body stays before `a` | the gap: the order is equal |
| `root_mem__move` | the same; a member function's body | the gap |
| `root_varfn__move` | the same; a function that a variable's initializer calls | the gap |
| `root_fn__cand` | a dropped candidate adds a direct need of `X<int>` between `a` and `c`; the need in a function template's body stays before `a` | needs after the first |
| `root_mem__cand` | the same; a member function's body | the same |
| `root_varfn__cand` | the same; a function that a variable's initializer calls | the same |

`ifu_fn_root`, wrong too: the direct need of `N<1>` moves over that of `N<2>`; a default argument that
nothing uses names a function whose body needs `N<1>`, and stays. Seen with needs after the first.

## The 8 `../anchor/cc_*` programs

In all of them the need of a constant variable in `h` moves over the direct need of `N<2>`. An earlier
need of the constant variable, which nothing uses, stays. The initializer of the constant variable
needs `N<1>`.

| program | constant variable and what its initializer goes through | the earlier need |
|---|---|---|
| `cc_vt_defarg`, `cc_vt_nsdmi` | `vt`, the address | a default argument, a default member initializer |
| `cc_wt_defarg`, `cc_wt_nsdmi` | `wt`, a constexpr call | the same two |
| `cc_ct_defarg`, `cc_ct_nsdmi` | `ct`, a const pointer, the address | the same two |
| `cc_zt_defarg`, `cc_zt_nsdmi` | `zt`, a lambda's body | the same two |

All 8 are seen only with **the needs of constant variables**. The needs of `N<1>` and `N<2>` themselves
are equal in both images, in number, order, place and kind.

## Does the log differ for every one of them?

**Yes, if each entry names what queued the body, and the log lists the needs of constant variables, those
after the first, and those in templates that nothing instantiates, each with its gap.** Where a
plainer log is equal although the program is wrong:

- without what queued the body (only the body that has the need): `queue_root_only`;
- without the needs of constant variables: the 8 `cc_*`;
- without the gap: `unsure_after_late`, `root_fn__move`, `root_mem__move`, `root_varfn__move`;
- without the needs in uninstantiated templates: `nondep_same_gap`;
- without the kind "in a default argument or default member initializer": `../anchor/sw_N_wrong`,
  `sw_S_wrong`, `sw_C_wrong` (the variables needed are 1, 2, 1 in both images);
- without the explicit instantiations as entries: `../late/extern_*_mv_def` and `../anchor/expl_move_*`
  (only the directive moves).

A need that only one compiler takes, and the front end does not see, is in no log.

## Right programs that the log refuses

- `../anchor/right_gap`: a dropped candidate adds a need of `X<int>` in the gap of the first one. This is
  the ordinary case of a harmless candidate.
- `../anchor/expl_extern`, `../late/extern_out_cls_d_{first,mid,end}`: the candidate adds a need.
- `../late/root_var__cand`: the candidate adds a need after the first.
- `../late/root_var__move`: a need after the first moves over a variable.
- `../late/extern_inl_cls_mv_need`: the need moves over a variable; the definition stays.
- `../anchor/sw_{N,S,C}_after`: a default argument or member initializer that nothing uses moves over the
  need of another variable, after the first need.

Right, and equal in the log: `../order/ctl`, `../late/place_*`, `kind_*`,
`../anchor/sw_{N,S,C}_right`, `../anchor/nested_body`, `../anchor/da_sizeof_*`, and
`nondep_plain_ctl` if the front end takes no need there (it makes no definition for it today).
`../anchor/iu_right_*` have no instantiated variable that is initialized at start-up, so nothing is
compared; there the friend finding decides.
