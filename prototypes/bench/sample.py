#!/usr/bin/env python3
"""Sample a running prototype from outside (so both frameworks are measured identically).
usage: sample.py PROCNAME T1,T2,... -> JSON line per sample time: rss/pss kB, cpu% since previous sample, gpu util/mem (nvidia-smi, system-wide)."""
import json, os, subprocess, sys, time
name, times = sys.argv[1], [float(x) for x in sys.argv[2].split(',')]
def pid():
    for _ in range(300):
        r = subprocess.run(['pgrep', '-n', '-x', name[:15]], capture_output=True, text=True)
        if r.stdout.strip(): return int(r.stdout.split()[0])
        time.sleep(0.1)
    sys.exit('process not found')
def cpu(p):
    f = open(f'/proc/{p}/stat').read().rsplit(')', 1)[1].split(); return (int(f[11]) + int(f[12])) / os.sysconf('SC_CLK_TCK')
def kv(p, fn, key):
    for l in open(f'/proc/{p}/{fn}'):
        if l.startswith(key): return int(l.split()[1])
def gpu():
    r = subprocess.run(['nvidia-smi', '--query-gpu=utilization.gpu,memory.used', '--format=csv,noheader,nounits'], capture_output=True, text=True).stdout.split(',')
    return int(r[0]), int(r[1])
p = pid(); t0 = time.time(); last_c, last_t = cpu(p), t0
for t in times:
    time.sleep(max(0, t0 + t - time.time()))
    try:
        c, now = cpu(p), time.time(); g = gpu()
        print(json.dumps({'t': t, 'rss_kb': kv(p, 'status', 'VmRSS:'), 'pss_kb': kv(p, 'smaps_rollup', 'Pss:'), 'cpu_pct': round(100 * (c - last_c) / (now - last_t), 1), 'gpu_util_pct_system': g[0], 'vram_mib_system': g[1]}), flush=True)
        last_c, last_t = c, now
    except FileNotFoundError: break
