"""Collect notices from the exact Cargo packages used for this target."""
import json
from pathlib import Path
import re
import subprocess
import sys

target, output = sys.argv[1:]
metadata = json.loads(subprocess.check_output([
    "cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", target
]))
texts = {}
lines = ["Bundled Rust dependencies", "Source archives and license declarations", ""]
for package in metadata["packages"]:
    if not package["source"]:
        continue
    name, version = package["name"], package["version"]
    label = f"{name} {version}"
    lines.append(f"{label} | {package['license']} | https://crates.io/crates/{name}/{version}")
    root = Path(package["manifest_path"]).parent
    files = [p for p in root.iterdir() if p.is_file() and
             re.match(r"^(licen[sc]e|copying|notice)", p.name, re.I)]
    if not files:
        fallback = {"BSL-1.0": "boost-1.0", "MPL-2.0": "mpl-2.0", "MIT": "webview2-com"}
        license_id = fallback.get(package["license"], "apache-2.0")
        if license_id == "apache-2.0" and "Apache-2.0" not in package["license"]:
            raise ValueError(f"Missing license for {label}")
        files.append(Path("licenses", license_id + ".txt"))
    if name == "epaint_default_fonts":
        files.extend((root / "fonts").glob("*.txt"))
    for file in sorted(files):
        text = file.read_text(encoding="utf-8-sig").strip()
        texts.setdefault(text, []).append(label)

for text, packages in texts.items():
    lines.extend(["", "=" * 72, ", ".join(packages), "", text])
Path(output).write_text("\n".join(lines), encoding="utf-8")
