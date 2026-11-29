p='/Volumes/AgentWork/slip-helper/slip/.worktrees/rev-208/crates/slip_digest/examples/digest_one.rs'
s=open(p).read()
old='        (slip_digest::map::map_unit(unit, &options, &identity), types)\n'
new='''        let zz = |f: &str| std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with(f)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).unwrap_or(0);
        let cpu = || std::fs::read_to_string("/proc/self/stat").ok().map(|s| { let r: Vec<i64> = s.rsplit(')').next().unwrap().split_whitespace().filter_map(|x| x.parse().ok()).collect(); (r[10] + r[11]) as u64 }).unwrap_or(0);
        let (h0, c0, zt) = (zz("VmHWM:"), cpu(), std::time::Instant::now());
        let m = slip_digest::map::map_unit(unit, &options, &identity);
        eprintln!("ZZTIME map_unit {:.3} cpu_ticks {} hwm_before {} hwm_after {} rss_after {}", zt.elapsed().as_secs_f64(), cpu() - c0, h0, zz("VmHWM:"), zz("VmRSS:"));
        (m, types)
'''
assert s.count(old)==1
open(p,'w').write(s.replace(old,new))
print("patched")
