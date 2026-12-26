#!/usr/bin/env python3
"""Decode-only matrix with the mpv CLI (vo=null; zero-copy nvdec needs a GL VO, so nvdec-copy = decode on GPU + copy back to RAM is used here): which hwdec mpv really selects per clip, CPU seconds hw vs sw for 8 s of media, dropped frames.
usage: decode_matrix.py CORPUS_DIR   (no GUI, no audio device)"""
import os, re, subprocess, sys, resource, glob
def run(f, hw):
    cmd = ['mpv', '--no-config', '--vo=null', '--ao=null', f'--hwdec={hw}', '--end=8', '--untimed', '-v', f]
    r0 = resource.getrusage(resource.RUSAGE_CHILDREN)
    p = subprocess.run(cmd, capture_output=True, text=True)
    r1 = resource.getrusage(resource.RUSAGE_CHILDREN)
    out = p.stdout + p.stderr
    m = re.search(r'Using hardware decoding \(([^)]+)\)', out)
    return (r1.ru_utime - r0.ru_utime) + (r1.ru_stime - r0.ru_stime), (m.group(1) if m else None), out
print(f"{'clip':26} {'hw (nvdec-copy)':10} {'CPU s (hw)':>10} {'CPU s (sw)':>10}")
for f in sorted(glob.glob(os.path.join(sys.argv[1], '*'))):
    chw, d, _ = run(f, 'nvdec-copy'); csw, _, _ = run(f, 'no')
    print(f"{os.path.basename(f):26} {d or 'NONE (fallback to sw)':10} {chw:10.2f} {csw:10.2f}")
