#!/usr/bin/env python3
"""Run a real benchmark executable, sample process RSS/CPU; never extrapolate RTF.
Usage: separation-bench.py REPORT_PREFIX EXECUTABLE MODEL INPUT NEW_OUTPUT
Linux sampler; Windows uses PowerShell/Get-Process instead (not claimed by this tool).
"""
import json, os, pathlib, platform, subprocess, sys, time
prefix, executable, model, source, output = sys.argv[1:]
root = pathlib.Path(prefix); root.parent.mkdir(parents=True, exist_ok=True)
ticks = os.sysconf('SC_CLK_TCK'); pages = os.sysconf('SC_PAGE_SIZE')
samples = []; start = time.monotonic(); previous = None; observed_pid = None
with open(prefix + '.log', 'w') as log:
    p = subprocess.Popen([executable, model, source, output, prefix + '.stages.json'], stdout=log, stderr=log)
    while p.poll() is None:
        try:
            # Some execution hosts expose a host /proc but launch in a PID namespace.
            # Match only this benchmark's unique report argument; never report a trampoline's RSS.
            if observed_pid is None:
                for proc in pathlib.Path('/proc').iterdir():
                    if not proc.name.isdigit(): continue
                    try:
                        args = (proc/'cmdline').read_bytes().split(b'\0')
                        if os.fsencode(prefix+'.stages.json') in args and args[0] == os.fsencode(executable):
                            observed_pid = int(proc.name); break
                    except OSError: pass
            if observed_pid is None: time.sleep(.05); continue
            fields = pathlib.Path(f'/proc/{observed_pid}/stat').read_text().split(') ', 1)[1].split()
            cpu = (int(fields[11]) + int(fields[12])) / ticks
            rss = int(fields[21]) * pages / 1048576
            now = time.monotonic() - start
            utilization = (cpu-previous[1]) / (now-previous[0])*100 if previous else None
            samples.append({'elapsed_seconds': now, 'rss_mb': rss, 'cpu_percent_one_core': utilization})
            previous = (now, cpu)
        except (OSError, ValueError, IndexError):
            pass
        time.sleep(.25)
code = p.wait(); elapsed = time.monotonic()-start
cpu_values = [s['cpu_percent_one_core'] for s in samples if s['cpu_percent_one_core'] is not None]
result = {'host': platform.platform(), 'architecture': platform.machine(), 'exit_code': code,
    'wall_seconds': elapsed, 'peak_ram_mb': max((s['rss_mb'] for s in samples), default=None),
    'mean_ram_mb': sum(s['rss_mb'] for s in samples)/len(samples) if samples else None,
    'mean_cpu_percent_one_core': sum(cpu_values)/len(cpu_values) if cpu_values else None,
    'max_cpu_percent_one_core': max(cpu_values, default=None),
    'logical_cores_os': os.cpu_count(), 'affinity_cores': len(os.sched_getaffinity(0)),
    'cpu_quota': pathlib.Path('/sys/fs/cgroup/cpu.max').read_text().strip(),
    'memory_limit_bytes': pathlib.Path('/sys/fs/cgroup/memory.max').read_text().strip(),
    'sample_interval_seconds': .25, 'sampler': 'host procfs PID matched by unique owned benchmark report argument', 'observed_pid': observed_pid, 'measurement_valid': bool(samples and max(s['rss_mb'] for s in samples)>1), 'samples': samples}
pathlib.Path(prefix+'.resources.json').write_text(json.dumps(result, indent=2))
print(json.dumps({k:v for k,v in result.items() if k != 'samples'}))
sys.exit(code)
