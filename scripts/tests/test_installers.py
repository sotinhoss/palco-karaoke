"""Exercise bootstrap orchestration without apt, network, Rust or installation."""
import io
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import unittest

BOOTSTRAP = Path(__file__).resolve().parents[1] / 'bootstrap-linux.sh'


class BootstrapTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.bin = self.root / 'bin'
        self.bin.mkdir()
        self.log = self.root / 'calls'
        self.release = self.root / 'os-release'
        self.release.write_text('ID=ubuntu\nVERSION_ID=24.04\n')
        # Substitute only the OS metadata location for a portable, isolated test.
        self.script = self.root / 'bootstrap.sh'
        self.script.write_text(BOOTSTRAP.read_text().replace('/etc/os-release', str(self.release)))
        self.archive = self.root / 'source.tar.gz'
        with tarfile.open(self.archive, 'w:gz') as archive:
            for name, content in {
                'palco/Cargo.toml': '[package]\nname="test"\n',
                'palco/scripts/install-linux.sh': 'printf "install %s\\n" "$*" >> "$TEST_LOG"\n',
            }.items():
                data = content.encode()
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
        self.command('uname', 'echo Linux')
        self.command('id', 'echo "${TEST_UID:-1000}"')
        self.command('dpkg', 'exit 0')
        self.command('sudo', 'echo "sudo $*" >> "$TEST_LOG"')
        self.command('rustup', 'echo "rustup $*" >> "$TEST_LOG"')
        self.command('curl', '''echo "curl $*" >> "$TEST_LOG"
if [ "${TEST_FAIL_DOWNLOAD:-0}" = 1 ]; then exit 22; fi
while [ "$#" -gt 0 ]; do
    if [ "$1" = -o ]; then cp "$TEST_ARCHIVE" "$2"; exit; fi
    shift
done
exit 2''')
        self.env = dict(os.environ, PATH=str(self.bin) + ':' + os.environ['PATH'],
                        TEST_LOG=str(self.log), TEST_ARCHIVE=str(self.archive),
                        CARGO_HOME=str(self.root / 'cargo'))

    def command(self, name, body):
        path = self.bin / name
        path.write_text('#!/bin/sh\nset -eu\n' + body + '\n')
        path.chmod(0o755)

    def run_installer(self, *args, **env):
        return subprocess.run(['bash', str(self.script), *args],
                              env=dict(self.env, **env), capture_output=True, text=True)

    def calls(self):
        return self.log.read_text() if self.log.exists() else ''

    def test_install_and_forward_version_and_skip_extras(self):
        result = self.run_installer('--ref', 'v0.1.0', '--skip-extras')
        self.assertEqual(result.returncode, 0, result.stderr)
        calls = self.calls()
        self.assertIn('sudo apt-get install', calls)
        self.assertIn('rustup toolchain install stable --profile minimal', calls)
        self.assertIn('/tarball/v0.1.0', calls)
        self.assertIn('install --skip-extras', calls)

    def test_download_failure_never_runs_installer(self):
        result = self.run_installer(TEST_FAIL_DOWNLOAD='1')
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn('\ninstall ', self.calls())

    def test_root_is_rejected_before_system_changes(self):
        result = self.run_installer(TEST_UID='0')
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.calls(), '')

    def test_unsupported_distribution_is_rejected(self):
        self.release.write_text('ID=fedora\nVERSION_ID=43\n')
        result = self.run_installer()
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(self.calls(), '')

    def test_invalid_options_do_not_change_system(self):
        for args in [('--unknown',), ('--ref',), ('--ref', 'main;echo bad')]:
            with self.subTest(args=args):
                self.assertEqual(self.run_installer(*args).returncode, 2)
        self.assertEqual(self.calls(), '')

    def test_help_needs_no_system_dependencies(self):
        self.assertEqual(self.run_installer('--help').returncode, 0)
        self.assertEqual(self.calls(), '')


if __name__ == '__main__':
    unittest.main()
