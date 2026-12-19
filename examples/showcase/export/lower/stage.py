"""Extract editor packages from Michael Altuna's original LowerSector.zip."""
import hashlib
from pathlib import Path
import shutil
import sys
import zipfile

SOURCE_SIZE = 501655150
SOURCE_HASH = '09f5a0582b785b2e4b480a96f663ff0f820ddc1e8b235864ae1acc69c4b491eb'
ROOT = Path(__file__).resolve().parent

def stage(path):
    if not path.is_file():
        raise SystemExit('Pass the original LowerSector.zip from https://michaelaltuna.com/lowersector')
    if path.stat().st_size != SOURCE_SIZE:
        raise SystemExit('Expected the original 501,655,150-byte LowerSector.zip. Download the file itself, not a ZIP of the shared folder.')
    digest = hashlib.sha256()
    with path.open('rb') as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b''):
            digest.update(chunk)
    if digest.hexdigest() != SOURCE_HASH:
        raise SystemExit('This archive differs from the tested release. Check its author, contents and version before updating the recipe.')
    content = ROOT / 'ue' / 'Content'
    target = content / 'LS_Mod'
    content.mkdir(parents=True, exist_ok=True)
    if target.exists() or target.is_symlink():
        raise SystemExit('Use a clean project directory for staging. The existing LS_Mod tree was left untouched.')
    with zipfile.ZipFile(path) as arc:
        files = [i for i in arc.infolist() if i.filename.startswith('LS_Mod/') and Path(i.filename).suffix in ('.umap', '.uasset')]
        if len(files) != 270 or 'LS_Mod/MA_Mod03.umap' not in arc.namelist():
            raise SystemExit('Unexpected Lower Sector editor package layout.')
        size = sum(i.file_size for i in files)
        if shutil.disk_usage(content).free < size + 96 * 1024**2:
            raise SystemExit('Insufficient space to stage project and lab outputs.')
        for info in files:
            rel = Path(info.filename)
            if '..' in rel.parts or rel.is_absolute() or rel.parts[0] != 'LS_Mod':
                raise ValueError(f'Unexpected package name {rel}')
            dst = content / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            with arc.open(info) as src, dst.open('xb') as f:
                shutil.copyfileobj(src, f)
        print(f'Staged {len(files)} CRC-checked Unreal packages ({size:,} bytes).')

if __name__ == '__main__':
    if len(sys.argv) != 2:
        raise SystemExit('Usage: python3 stage.py /path/to/LowerSector.zip')
    stage(Path(sys.argv[1]).resolve())
