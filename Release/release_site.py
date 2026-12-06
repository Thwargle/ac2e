"""Generate the public page and updater feed from finished release artifacts."""
import hashlib
import json
import re
import shutil
import sys
from pathlib import Path

def generate(output, version):
    if not re.fullmatch(r'\d{1,4}\.\d{1,4}\.\d{1,4}', version):
        raise ValueError('Invalid product version')
    filename = f'AC2-Unreal-Setup-{version}.exe'
    installer = output / filename
    size = installer.stat().st_size
    with installer.open('rb') as stream:
        digest = hashlib.file_digest(stream, 'sha256').hexdigest()
    release = f'https://thwargle.com/downloads/ac2/v{version}/'
    notes = release + 'RELEASE-NOTES.txt'
    feed = dict(product='ac2-unreal-windows-x64', version=version, installer=release+filename, bytes=size, sha256=digest)
    site = output / 'site'
    site.mkdir(exist_ok=True)
    template = Path(__file__).parent / 'site'
    text = (template/'index.html').read_text(encoding='utf-8')
    linux_name = f'AC2-Unreal-Linux-x86_64-{version}.tar.gz'
    linux = output / linux_name
    if linux.exists():
        with linux.open('rb') as stream:
            linux_hash = hashlib.file_digest(stream, 'sha256').hexdigest()
        if linux.with_suffix('.gz.sha256').read_text().strip() != f'{linux_hash}  {linux_name}':
            raise ValueError('Linux checksum disagrees with archive')
        feed['linux'] = dict(archive=release+linux_name, bytes=linux.stat().st_size, sha256=linux_hash)
        text = text.replace('@LINUX_URL@', release+linux_name).replace('@LINUX_SIZE@', f'{linux.stat().st_size/1048576:.1f} MiB')
        text = text.replace('<!--linux-->', '').replace('<!--/linux-->', '')
    else:
        text = re.sub(r'<!--linux-->.*?<!--/linux-->', '', text, flags=re.S)
    for key, value in dict(INSTALLER=feed['installer'], VERSION=version, SIZE=f'{size/1048576:.1f} MiB', HASH=digest, NOTES=notes, CHECKSUM=release+'SHA256SUMS.txt').items():
        text = text.replace('@'+key+'@',value)
    (site/'index.html').write_text(text,encoding='utf-8')
    (site/'release.json').write_text(json.dumps(feed, indent=2)+'\n',encoding='utf-8')
    shutil.copyfile(Path(__file__).parent / 'notes' / (version + '.txt'), output / 'RELEASE-NOTES.txt')
    for filename in ['site.css','keyart.png']:
        shutil.copyfile(template/filename, site/filename)
    (output/'SHA256SUMS.txt').write_text(digest+'  '+installer.name+'\n',encoding='ascii')
    print(f'{installer.name}  {size} bytes  SHA-256 {digest}')

if __name__ == '__main__':
    generate(Path(sys.argv[1]), sys.argv[2])

