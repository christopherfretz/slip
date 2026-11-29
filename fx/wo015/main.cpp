);

        assert!(!all_written_refs(u).iter().any(|r| r.role == Role::Operator));

        let walked = operator_exprs(u);
        // Only `c + 1`, `-c`, and `p[0]` have class-typed operands;
        // `(int)c + 1` and `c.operator int() + 1` have `int` operands and must
        // NOT be yielded.
        assert_eq!(
            walked.len(),
            3,
            