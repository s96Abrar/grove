"""Policy for the Linux preview workflow (docs/LINUX.md, "CI").

- linux.yml pins every action to a full commit SHA, the same SHA ci.yml uses for that action.
- The Swift container is pinned by digest.
- Every cargo build, test, clippy, run or check in linux.yml and scripts/check-linux.sh is --locked.
- The Rust toolchain in linux/rust-toolchain.toml matches the one linux.yml installs.
- The Linux job is not part of the release gate: release.yml still needs quality from ci.yml and never mentions linux.yml.
"""
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def read(path):
    return (ROOT / path).read_text(encoding="utf-8")


def main():
    errors = []
    linux = read(".github/workflows/linux.yml")
    ci = read(".github/workflows/ci.yml")
    release = read(".github/workflows/release.yml")

    ci_pins = dict(re.findall(r"uses:\s*([\w./-]+)@([0-9a-f]{40})", ci))
    for reference in re.findall(r"uses:\s*(\S+)", linux):
        match = re.fullmatch(r"([\w./-]+)@([0-9a-f]{40})", reference)
        if not match:
            errors.append(f"linux.yml: {reference} is not pinned to a full commit SHA")
            continue
        action, sha = match.groups()
        if action in ci_pins and ci_pins[action] != sha:
            errors.append(f"linux.yml: {action} is pinned to {sha}, but ci.yml uses {ci_pins[action]}")

    image = re.search(r"image:\s*(\S+)", linux)
    if not image or not re.fullmatch(r"swift:[\w.\-]+@sha256:[0-9a-f]{64}", image.group(1)):
        errors.append("linux.yml: the Swift container must be pinned by sha256 digest")

    scripts = {"linux.yml": linux, "scripts/check-linux.sh": read("scripts/check-linux.sh")}
    for name, text in scripts.items():
        for number, line in enumerate(text.splitlines(), 1):
            if re.search(r"(^|&&|;|\|\|)\s*cargo (build|test|clippy|run|check|fetch|metadata)\b", line.strip()) and "--locked" not in line:
                errors.append(f"{name}:{number}: cargo call without --locked: {line.strip()}")

    toolchain = re.search(r'channel\s*=\s*"([^"]+)"', read("linux/rust-toolchain.toml"))
    installed = re.search(r"rustup toolchain install (\S+)", linux)
    if not toolchain or not installed or toolchain.group(1) != installed.group(1):
        errors.append("linux.yml must install the Rust version from linux/rust-toolchain.toml")

    if "contents: read" not in linux:
        errors.append("linux.yml must grant only contents: read")
    for job in ("linux-preview:", "swift-shared-checks:"):
        if job not in linux:
            errors.append(f"linux.yml is missing the {job.rstrip(':')} job")

    if "uses: ./.github/workflows/ci.yml" not in release or "needs: quality" not in release:
        errors.append("release.yml must still gate on ci.yml (needs: quality)")
    if "linux.yml" in release:
        errors.append("release.yml must not mention linux.yml: the Linux preview is not a release gate")

    if errors:
        print("\n".join(errors))
        return 1
    print("PASS: workflow policy (Linux preview)")
    return 0


if __name__ == "__main__":
    sys.exit(main())
