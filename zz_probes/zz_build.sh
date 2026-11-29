#!/usr/bin/env bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-206 && source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
L=/build/slip-helper/zz-206b/logs
cargo test --no-run --message-format=json-render-diagnostics > $L/head_test.jsonl 2> $L/head_test.err; echo "test build exit $?" >> $L/build.done
cargo test --no-run --message-format=json-render-diagnostics -p slip_kiln -p slip_digest -p slip_script -p slip_refactor -p slip_cli > $L/head_kiln.jsonl 2> $L/head_kiln.err; echo "kiln build exit $?" >> $L/build.done
cargo metadata --no-deps --format-version 1 > $L/meta.json; echo "meta exit $?" >> $L/build.done
