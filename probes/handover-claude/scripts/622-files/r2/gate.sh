L=$BUILD/622-scratch; R="bash $L/runfirst.sh"
until grep -q ^END $L/N-pit.log; do sleep 5; done
bash $L/own3.sh
$R $L/Q-dv.log test --no-fail-fast -p slip_digest -p slip_verify -p slip_model
$R $L/Q-cli1.log test --no-fail-fast -p slip_cli --test args --test cli --test declare --test enumerate --test g1 --test gstr --test identifier_obligation --test image --test insertions --test locate --test m4_multipass --test migrate_survey --test names_relocation --test negatives_cost --test owned_lists --test ownership_fold --test ownership_observers --test pitfalls --test rebuilt --test rename --test stages --test tasks --test transform_map --test verify --test verify_job --test verify_overlay --test verify_sites --test wp283_rule_u --test wp463_retirement --test wp477_worker_loss --test wp495_status --test wp530_driver
$R $L/Q-wi.log test --no-fail-fast -p slip_cli --test verify_wrong_images
$R $L/Q-mr.log test --no-fail-fast -p slip_cli --test migrate_run                                             
$R $L/Q-rel.log test --no-fail-fast -p slip_cli --test relocate_render_verify --test relocate_wraps_cost --test relocate_wraps_disk --test relocate_wraps_plain --test relocate_wraps_raw --test relocate_wraps_w1
$R $L/Q-lib.log test --no-fail-fast -p slip_cli --lib --bins
