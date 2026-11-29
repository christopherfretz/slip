#!/bin/bash
cd /Volumes/AgentWork/slip-helper/slip/.worktrees/rev-180d || exit 1
source /Volumes/AgentWork/slip-helper/scripts/env.sh >/dev/null 2>&1
export SLIP_TEST_ROOT=/build/slip-helper/zz-180e
L=/Volumes/AgentWork/slip-helper/.build/review-180/e/mut/rt
mkdir -p $L
for m in "$@"; do
  case $m in
  M5_*)
    ZZ_MUT=$m cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists --test ownership_fold --test stages --test args --test gstr --test verify --test verify_overlay --test rename --test enumerate --test verify_job --test zz_obs180e --test zz_gstr180e --test zz_rename180e --test zz_enum180e > $L/$m.cli.log 2>&1; echo "EXIT $?" >> $L/$m.cli.log
    case $m in M5_tainted_only) ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --test rules --test owned_lists --test map --test inert -- --skip cost > $L/$m.digest.log 2>&1; echo "EXIT $?" >> $L/$m.digest.log
      ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --lib -- late_tests owned_lists > $L/$m.late.log 2>&1; echo "EXIT $?" >> $L/$m.late.log;; esac
    ;;
  *)
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --test rules --test owned_lists --test map -- --skip cost > $L/$m.digest.log 2>&1; echo "EXIT $?" >> $L/$m.digest.log
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --lib -- late_tests owned_lists > $L/$m.late.log 2>&1; echo "EXIT $?" >> $L/$m.late.log
  case $m in base|D_*|M_*note|F4_pending_unset) ZZ_MUT=$m cargo test --no-fail-fast -p slip_digest --test inert > $L/$m.inert.log 2>&1; echo "EXIT $?" >> $L/$m.inert.log;; esac
  case $m in base|F4_sfd1_off|F4_sfd5_off) ZZ_MUT=$m cargo test --no-fail-fast -p slip_kiln --lib fr4_tests > $L/$m.kiln.log 2>&1; echo "EXIT $?" >> $L/$m.kiln.log;; esac
  extra=""; case $m in base|M_pp|F4_pending_unread|F4_pending_unset) extra="--test ownership_fold --test stages --test args";; esac
  ZZ_MUT=$m cargo test --no-fail-fast -p slip_cli --test rebuilt --test ownership_observers --test owned_lists --test zz_obs180e $extra > $L/$m.cli.log 2>&1; echo "EXIT $?" >> $L/$m.cli.log
  ;;
  esac
  echo "$m done" >> $L/progress
done
echo ALLDONE >> $L/progress
