#!/bin/bash
cd $BUILD/wt/613
cargo test --no-run -p slip_model -p slip_verify -p slip_digest && cargo test --no-run -p slip_cli --bin slip --test verify_wrong_images --test migrate_run
