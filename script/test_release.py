"""Regression checks for the release gate without network or signing credentials."""
import plistlib
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path

from appcast import NS, RELEASES
from release import next_version
from verify_release import verify_metadata


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.archive = Path(directory.name) / "Brewbit-1.0.0-macOS-arm64.zip"
        self.archive.write_bytes(b"fixture")
        self.info = plistlib.loads(Path("script/Info.plist").read_bytes())
        self.info.update(CFBundleVersion="38", CFBundleShortVersionString="1.0.0")
        self.previous = self.info.copy()
        self.item = ET.Element("item")
        for field, key in (("version", "CFBundleVersion"), ("shortVersionString", "CFBundleShortVersionString"),
                           ("minimumSystemVersion", "LSMinimumSystemVersion")):
            ET.SubElement(self.item, f"{{{NS}}}{field}").text = self.info[key]
        ET.SubElement(self.item, "description").text = "Changes"
        self.enclosure = ET.SubElement(self.item, "enclosure", {
            "url": f"{RELEASES}/v1.0.0/{self.archive.name}", "length": "7", f"{{{NS}}}edSignature": "fixture",
        })

    def verify(self):
        return verify_metadata(self.info, self.previous, self.item, self.archive)

    def test_release_floor_and_patch(self):
        self.assertEqual(next_version((1, 0, 0), (0, 5, 0)), (1, 0, 0))
        self.assertEqual(next_version((1, 0, 0), (1, 0, 0)), (1, 0, 1))
        self.assertEqual(self.verify(), "fixture")

    def test_rejects_changed_trust_settings(self):
        for key in ("SUPublicEDKey", "SUFeedURL", "CFBundleIdentifier"):
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.previous = {**self.info, key: "unexpected"}
                self.verify()

    def test_rejects_mismatched_download(self):
        for key in ("length", "url"):
            original = self.enclosure.get(key)
            self.enclosure.set(key, "incorrect")
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.verify()
            self.enclosure.set(key, original)

    def test_rejects_wrong_feed_build(self):
        self.info["CFBundleVersion"] = "39"
        with self.assertRaises(ValueError):
            self.verify()


if __name__ == "__main__":
    unittest.main()
