"""Generate release notes and print the bundle version from the repository root."""
import os
import re
import subprocess
from pathlib import Path


def git(*args):
    return subprocess.check_output(["git", *args], text=True).strip()


def version_tuple(version):
    return tuple(map(int, version.split(".")))


def next_version(floor, previous):
    if not previous or floor > previous:
        return floor
    major, minor, patch = previous
    return major, minor, patch + 1


def main():
    manifest = Path("Cargo.toml").read_text()
    floor = version_tuple(re.search(r'^version = "(\d+\.\d+\.\d+)"$', manifest, re.M)[1])
    tags = sorted(
        (version_tuple(tag[1:]), tag)
        for tag in git("tag", "--merged", "HEAD").splitlines()
        if re.fullmatch(r"v\d+\.\d+\.\d+", tag)
    )
    # Reuse the version on a retry, even if publishing failed after tagging.
    current = None
    if tags and git("rev-list", "-1", tags[-1][1]) == git("rev-parse", "HEAD"):
        current, _ = tags.pop()
    previous, tag = tags[-1] if tags else (None, None)
    version = ".".join(map(str, current or next_version(floor, previous)))
    sections = re.split(r"^## (\d+\.\d+\.\d+)\s*$", Path("CHANGELOG.md").read_text(), flags=re.M)
    notes = dict(zip(sections[1::2], sections[2::2])).get(version, "").strip()
    if not notes:
        notes = git("log", "--no-merges", "--format=- %s", f"{tag}..HEAD" if tag else "HEAD")
    notes += "\n\n**macOS 14+ · Apple Silicon · Homebrew**\n\n"
    notes += "Ad hoc signature only. The optional installer packages are unsigned. "
    notes += "This build is not notarized and Gatekeeper may block it.\n"
    directory = Path(os.environ.get("BREWBIT_DIST", "dist"))
    directory.mkdir(exist_ok=True)
    (directory / "RELEASE_NOTES.md").write_text(notes)
    print(version)


if __name__ == "__main__":
    main()
