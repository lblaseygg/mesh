"""Install the Rust toolchain named by rust-toolchain.toml.

The channel, components, and targets are read from the file. Nothing in the
Dockerfile hardcodes the Rust version.
"""

import pathlib
import subprocess
import sys
import tomllib

PIN = pathlib.Path("/tmp/mesh-toolchain/rust-toolchain.toml")


def main() -> None:
    doc = tomllib.loads(PIN.read_text())
    toolchain = doc["toolchain"]
    channel = toolchain["channel"]
    if not isinstance(channel, str) or not channel.strip():
        sys.exit("rust-toolchain.toml has no toolchain.channel")

    cmd = ["rustup", "toolchain", "install", channel, "--profile", "minimal"]
    components = toolchain.get("components", [])
    targets = toolchain.get("targets", [])
    if not isinstance(components, list) or not isinstance(targets, list):
        sys.exit("toolchain.components and toolchain.targets must be arrays")
    for component in components:
        cmd.extend(["--component", str(component)])
    for target in targets:
        cmd.extend(["--target", str(target)])

    print("installing from rust-toolchain.toml:", " ".join(cmd), flush=True)
    subprocess.check_call(cmd)
    subprocess.check_call(["rustup", "default", channel])

    version = subprocess.check_output(["rustc", "--version"], text=True)
    if channel not in version:
        sys.exit(f"rustc reports {version!r}, expected channel {channel}")

    installed = subprocess.check_output(
        ["rustup", "component", "list", "--installed"], text=True
    )
    for component in components:
        name = str(component)
        ok = any(
            line == name or line.startswith(name + "-") for line in installed.splitlines()
        )
        if not ok:
            sys.exit(f"rustup did not install component {name} from rust-toolchain.toml")
    print(version, end="")


if __name__ == "__main__":
    main()
