"""Prepare matching macOS app-group entitlements before signing nested code."""
import plistlib
import re
import sys
from pathlib import Path


def configure(app: Path, team: str, output: Path):
    if not re.fullmatch(r"[A-Z0-9]{10}", team):
        raise ValueError("Invalid Developer ID team")
    group = f"{team}.local.hoxim.brewbit.activity"
    extension = app / "Contents/PlugIns/BrewbitWidget.appex"
    for target, name in [(app, "app"), (extension, "widget")]:
        path = target / "Contents/Info.plist"
        info = plistlib.loads(path.read_bytes())
        info["BrewbitWidgetGroup"] = group
        path.write_bytes(plistlib.dumps(info))
        rights = {"com.apple.security.application-groups": [group]}
        if name == "widget":
            rights["com.apple.security.app-sandbox"] = True
        (output / f"{name}.entitlements").write_bytes(plistlib.dumps(rights))


if __name__ == "__main__":
    configure(Path(sys.argv[1]), sys.argv[2], Path(sys.argv[3]))
