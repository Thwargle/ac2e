"""Assemble a native Linux Shipping archive using explicit Unix executable permissions."""
import hashlib
import io
import os
from pathlib import Path
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[1]
BIN = Path('AC2Unreal/Binaries/Linux')
GAME = BIN / 'AC2Unreal-Linux-Shipping'
HELPERS = ('ac2-network-bridge', 'ac2-audio-player')


def build(output, version):
    source = output / 'linux-game'
    bridges = output / 'linux-bridges'
    files = {Path('NOTICES.txt'): source / 'NOTICES.txt'}
    for folder in ('AC2Unreal', 'Engine'):
        for path in (source / folder).rglob('*'):
            relative = path.relative_to(source)
            if path.is_symlink() or 'Saved' in relative.parts:
                raise ValueError(f'Unexpected path in Shipping stage: {relative}')
            if path.is_file() and path.suffix.lower() not in ('.debug', '.sym', '.pdb'):
                if path.suffix.lower() in ('.sdat', '.pem', '.pfx', '.pcap', '.pcapng', '.journal', '.exe') or path.name.lower() in (
                        'portal.dat', 'cell_1.dat', 'cell_2.dat', 'country.dat', 'highres.dat', 'profiles.json') or path.match('local_*.dat'):
                    raise ValueError(f'Unexpected private or Windows file in Shipping stage: {relative}')
                files[relative] = path
    for name in HELPERS:
        files[BIN / name] = bridges / name
    for relative in (GAME, *(BIN / name for name in HELPERS)):
        with files[relative].open('rb') as stream:
            header = stream.read(64)
        if header[:6] != b'\x7fELF\x02\x01' or header[18:20] != b'\x3e\x00':
            raise ValueError(f'Expected a native Linux x86_64 executable: {relative}')
    if not any(key.suffix == '.pak' for key in files):
        raise ValueError('Missing cooked game content')
    if not (bridges / 'Notices/Rust/COMPONENTS.txt').is_file():
        raise ValueError('Missing Linux bridge dependency notices')
    for path in (bridges / 'Notices').rglob('*'):
        if path.is_file():
            files[path.relative_to(bridges)] = path
    for rel, src in {
        'Play-AC2': 'Release/Play-AC2', 'README-Linux.txt': 'Release/README-Linux.txt',
        'RELEASE-NOTES.txt': f'Release/notes/{version}-linux.txt', 'Notices/Credits.txt': 'Release/Credits.txt',
        'Notices/AGPL-3.0.txt': 'References/AC2_Rusted/LICENSE', 'Notices/AC2_Rusted.md': 'References/AC2_Rusted/NOTICE.md',
        'Notices/Audio.md': 'Audio/Bridge/NOTICE.md', 'Notices/Network.md': 'Network/Bridge/NOTICE.md',
    }.items():
        files[Path(rel)] = ROOT / src
    if files[Path('Play-AC2')].read_bytes().split(b'\n', 1)[0] != b'#!/usr/bin/env python3':
        raise ValueError('Linux launcher needs a Unix shebang and LF line endings')
    prefix = f'AC2-Unreal-Linux-x86_64-{version}'
    archive = output / (prefix + '.tar.gz')
    fd, temp = tempfile.mkstemp(dir=output, suffix='.tar.gz')
    os.close(fd)
    try:
        with tarfile.open(temp, 'w:gz', compresslevel=6, dereference=True) as tar:
            data = (version + '\n').encode()
            meta = tarfile.TarInfo(prefix + '/VERSION')
            meta.size = len(data)
            tar.addfile(meta, io.BytesIO(data))
            for rel, path in sorted(files.items()):
                meta = tar.gettarinfo(str(path), prefix + '/' + rel.as_posix())
                meta.uid = meta.gid = 0
                meta.uname = meta.gname = ''
                with path.open('rb') as file:
                    first = file.read(4)
                    file.seek(0)
                    meta.mode = 0o755 if first == b'\x7fELF' or first.startswith(b'#!') else 0o644
                    tar.addfile(meta, file)
        os.replace(temp, archive)
    finally:
        Path(temp).unlink(missing_ok=True)
    with archive.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    archive.with_name(archive.name + '.sha256').write_bytes(f'{digest}  {archive.name}\n'.encode())
    print(f'{archive.name}: {archive.stat().st_size} bytes, SHA-256 {digest}')


if __name__ == '__main__':
    build(Path(sys.argv[1]), sys.argv[2])
