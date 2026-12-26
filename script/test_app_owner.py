"""Exercise the PKG handoff without touching /Applications or invoking chown."""
from pathlib import Path
import subprocess
import tempfile
import unittest


class OwnerTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name).resolve()
        self.app = self.root / "Brewbit.app"
        self.app.mkdir()
        self.marker = self.root / "requested"
        self.script = Path(__file__).with_name("app-owner.sh").read_text()
        self.script = self.script.replace("/Applications/Brewbit.app", str(self.app))
        self.script = self.script.replace("/usr/bin/stat -f %u /dev/console", "echo 501")
        self.script = self.script.replace('/usr/bin/id -G "$uid"', "echo 20 80")
        self.script = self.script.replace('/usr/bin/id -g "$uid"', "echo 20")
        self.script = self.script.replace("/usr/bin/codesign -dv --verbose=4 .", "echo CDHash=abc")
        self.script = self.script.replace("/usr/bin/codesign --verify", "true --verify")
        self.script = self.script.replace("@CDHASH@", "abc")
        self.script = self.script.replace("/usr/bin/find -P -x", "/usr/bin/find -P")
        self.script = self.script.replace("! -user root", "! -uid $(id -u)")
        self.script = self.script.replace("/usr/sbin/chown", f'printf "%s " > "{self.marker}"')

    def check_script(self, script, volume="/"):
        self.assertNotIn("/usr/sbin/chown", script)
        self.assertNotIn("/Applications/Brewbit.app", script)
        return subprocess.run(["/bin/bash", "-c", script, "postinstall", "pkg", "/", volume],
                              capture_output=True, text=True)

    def test_admin_bundle_only(self):
        result = self.check_script(self.script)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.marker.read_text().strip(), "-n -R -P -x 501:20 .")

    def test_skip_other_sessions_and_builds(self):
        for script in [self.script.replace("echo 501", "echo 0"),
                       self.script.replace("echo 20 80", "echo 20"),
                       self.script.replace("CDHash=abc", "CDHash=def")]:
            self.assertEqual(self.check_script(script).returncode, 0)
            self.assertFalse(self.marker.exists())
        self.assertEqual(self.check_script(self.script, "/Volumes/Other").returncode, 0)
        self.assertFalse(self.marker.exists())

    def test_reject_invalid_signature_and_external_hardlink(self):
        self.assertNotEqual(self.check_script(self.script.replace("true --verify", "false --verify")).returncode, 0)
        self.assertFalse(self.marker.exists())
        outside = self.root / "outside"
        outside.touch()
        (self.app / "link").hardlink_to(outside)
        self.assertEqual(self.check_script(self.script).returncode, 0)
        self.assertFalse(self.marker.exists())

    def test_policy_denial_keeps_install_usable(self):
        result = self.check_script(self.script.replace(f'printf "%s " > "{self.marker}"', 'false'))
        self.assertEqual(result.returncode, 0)
        self.assertIn("may require authorization", result.stderr)


if __name__ == "__main__":
    unittest.main()
