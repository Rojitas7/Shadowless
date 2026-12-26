#!/usr/bin/env python3
import json,statistics as st,re,sys
rows=[json.loads(l) for l in open(sys.argv[1])]
for app in ('qt','slint'):
    R=[r for r in rows if r['app']==app and len(r['samples'])==4]
    def med(f):
        v=[f(r) for r in R]; return f"{st.median(v):.0f} [{min(v):.0f}-{max(v):.0f}]"
    print(app,len(R),'valid of',sum(r['app']==app for r in rows),'runs')
    for i,lab in enumerate(['library idle 1.5s','playing 4.5s','playing 6.5s','after stop 9.5s']):
        print(' ',lab,'| PSS MB',med(lambda r:r['samples'][i]['pss_kb']/1024),'| RSS MB',med(lambda r:r['samples'][i]['rss_kb']/1024),'| CPU%',med(lambda r:r['samples'][i]['cpu_pct']),'| dVRAM MiB',med(lambda r:r['samples'][i]['vram_mib_system']-r['vram_base_mib']))
    print('  drops',[int(m.group(1)) if (m:=re.search(r'drop=(\d+)',r['mpv'])) else None for r in R],'| first_frame ms',[r['bench']['first_frame_ms'] if r['bench'] else None for r in R])
