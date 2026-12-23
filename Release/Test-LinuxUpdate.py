#!/usr/bin/env python3
"""Exercise Linux update selection, integrity, atomic installation and execution modes."""
import hashlib
import io
import json
from pathlib import Path
import runpy
import tarfile
import tempfile
import unittest
from unittest import mock

launcher = runpy.run_path(str(Path(__file__).with_name('Play-AC2')))
number = '0.11.4'


class LaunchOptions(unittest.TestCase):
    def test_vr_opt_in(self):
        with tempfile.TemporaryDirectory() as temp, mock.patch.dict('os.environ', XDG_CONFIG_HOME=temp, XDG_DATA_HOME=temp):
            data = Path(temp)
            (data / 'VERSION').write_text(number)
            for name in ('portal.dat', 'cell_1.dat', 'local_English.dat'):
                (data / name).touch()
            for flags, expected in [([], '-nohmd'), (['--vr'], '-vr'), (['-vr'], '-vr')]:
                with self.subTest(flags=flags), mock.patch('sys.argv', ['Play-AC2', '--dat-dir', temp, *flags]), \
                        mock.patch.dict(launcher['main'].__globals__, __file__=str(data / 'Play-AC2'), latest=lambda *_: data), \
                        mock.patch('os.chdir'), mock.patch('os.execv') as launch:
                    launcher['main']()
                    argv = launch.call_args.args[1]
                    self.assertEqual([a for a in argv if a in ('-vr', '-nohmd')], [expected])
                    self.assertIn('-AC2DatDir=' + temp, argv)


class Downloads:
    def __init__(self, archive):
        self.archive = archive
        self.asset = dict(archive=f"{launcher['BASE']}/v{number}/AC2-Unreal-Linux-x86_64-{number}.tar.gz",
                          bytes=len(archive), sha256=hashlib.sha256(archive).hexdigest())

    def open(self, url, timeout):
        if url == launcher['FEED']:
            return io.BytesIO(json.dumps(dict(version=number, linux=self.asset)).encode())
        if url == self.asset['archive']:
            return io.BytesIO(self.archive)
        raise AssertionError(url)


def fixture():
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode='w:gz') as tar:
        for file in launcher['REQUIRED']:
            content = number.encode() if file.name == 'VERSION' else b'fixture'
            entry = tarfile.TarInfo(f'AC2-Unreal-Linux-x86_64-{number}/{file.as_posix()}')
            entry.mode = 0o644 if file.name == 'VERSION' else 0o755
            entry.size = len(content)
            tar.addfile(entry, io.BytesIO(content))
    return Downloads(buf.getvalue())


class Updates(unittest.TestCase):
    def test_installs_verified_version(self):
        service = fixture()
        with tempfile.TemporaryDirectory() as temp:
            versions = Path(temp, 'versions')
            versions.mkdir()
            base = Path(temp, 'original')
            base.mkdir()
            (base / 'VERSION').write_text('0.11.3')
            entry = launcher['release'](service)
            launcher['install'](service, *entry, versions)
            selected = launcher['latest'](base, versions)
            self.assertEqual(selected, versions / number)
            self.assertTrue((selected / launcher['GAME']).stat().st_mode & 0o100)
            self.assertEqual((base / 'VERSION').read_text(), '0.11.3')

    def test_rejects_incomplete_and_altered_downloads(self):
        for field, value in [('bytes', 10), ('bytes', 99999), ('sha256', '0' * 64)]:
            with self.subTest(field=field, value=value), tempfile.TemporaryDirectory() as temp:
                service = fixture()
                service.asset[field] = value
                with self.assertRaises(ValueError):
                    launcher['install'](service, *launcher['release'](service), Path(temp))
                self.assertEqual(list(Path(temp).iterdir()), [])

    def test_rejects_wrong_platform_and_destination(self):
        for url in ['https://thwargle.com/windows.exe', 'https://example.org/client.tar.gz']:
            service = fixture()
            service.asset['archive'] = url
            with self.assertRaises(ValueError):
                launcher['release'](service)


if __name__ == '__main__':
    unittest.main()
