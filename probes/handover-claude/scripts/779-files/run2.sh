# run2.sh <tag> <worktree> <list>: run the listed engine tests against bin-<tag>/slip
. $ENV_FILE; T=$1; O=$BUILD/tokdef/bin-$T; L=$BUILD/tokdef/log-$T-migrate_run; mkdir -p $L; find $L -mindepth 1 -delete
export SLIP_REAL=$O/slip SLIP_LOG=$L; cd $2/crates/slip_cli
$O/migrate_run.643f7a39a46ccd09 --test-threads=4 --exact $(cat $3) > $O/tests.out 2>&1; echo "RUN DONE $?" >> $O/tests.out
