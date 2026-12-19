#!/usr/bin/env python3
"""Build full and compact Schwartz texture sets from CC0 scene assets."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent
SCENES = ('lower','nama','cove')


def run(scene, script, *args):
    command = [sys.executable, ROOT / scene / script, *args]
    subprocess.run(command,check=True)


def build(scene, opts):
    output = opts.out.resolve() / scene
    source = ROOT / scene
    print(f'Building {scene} into {output}', flush=True)
    if scene=='lower':
        args = ('--source',opts.lower_source.resolve(),'--decals',source/'overrides')
        run(scene,'cook.py',*args,'--out',output)
        run(scene,'cook.py',*args,'--size','512','--out',output/'compact')
    elif scene=='nama':
        run(scene,'gather.py')
        run(scene,'cook.py','--out',output)
        run(scene,'cook.py','--size','512','--out',output/'compact')
        run(scene,'sky.py','--out',output)
    elif scene=='cove':
        run(scene,'cook.py','--out',output,'--resume')
        run(scene,'verify.py','--out',output)
        run(scene,'sky.py','--out',output)


def check(scene, output):
    expected = json.loads((ROOT/'reference.json').read_text())[scene]
    mismatched = []
    for name,digest in expected.items():
        path = output / scene / name
        if not path.is_file() or sha256(path.read_bytes()).hexdigest()!=digest:
            mismatched.append(name)
    if mismatched:
        raise SystemExit(f"{scene} differs from the reference in {len(mismatched)} output files. "
                         f"First differences: {', '.join(mismatched[:8])}")
    print(f'{scene} matched {len(expected)} reference files',flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('scene',choices=('all',*SCENES))
    parser.add_argument('--lower-source',type=Path,help='The original LowerSector.zip archive')
    parser.add_argument('--out',type=Path,default=Path('cooked'))
    parser.add_argument('--check',action='store_true',help='Check existing output against SHA-256 reference hashes without rebuilding')
    opts = parser.parse_args()
    selected = SCENES if opts.scene=='all' else (opts.scene,)
    if 'lower' in selected and not opts.check:
        if not opts.lower_source or not opts.lower_source.is_file():
            parser.error('Supply --lower-source with the path to the original LowerSector.zip')
    for scene in selected:
        if opts.check:
            check(scene,opts.out)
        else:
            build(scene,opts)


if __name__ == '__main__':
    main()
