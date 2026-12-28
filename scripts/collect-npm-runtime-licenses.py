"""Regenerate the lockfile inventory and exact installed npm runtime notices.

Run after npm ci. This does not claim per-platform executable-level compliance.
SPDX-License-Identifier: GPL-3.0-only
"""
import csv
import hashlib
import io
import json
from pathlib import Path
import re
import zipfile

root = Path(__file__).resolve().parents[1]
out = root / "docs/contextmd"
packages = json.loads((root / "package-lock.json").read_text())["packages"]
pattern = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([._ -].*)?$", re.I)
inventory = []
runtime = []
notices = {}
for path, record in sorted(packages.items()):
    if not path.startswith("node_modules/"):
        continue
    source = root / path
    manifest = source / "package.json"
    installed = json.loads(manifest.read_text()) if manifest.is_file() else {}
    version = record.get("version", "")
    if installed and installed.get("version") != version:
        raise SystemExit(f"Installed version differs from lockfile: {path}")
    license_value = record.get("license", "")
    inventory.append((path, version, license_value, installed.get("license", ""),
                      bool(record.get("dev")), bool(record.get("optional")), bool(installed)))
    if record.get("dev"):
        continue
    if not installed and not record.get("optional"):
        raise SystemExit(f"Runtime package not installed: {path}")
    files = sorted(x for x in source.iterdir() if x.is_file() and pattern.match(x.name)) if installed else []
    if installed and not files:
        raise SystemExit(f"License/notice absent: {path}")
    for file in files:
        notices[f"{path}/{file.name}"] = file.read_bytes()
    runtime.append((path, version, license_value, bool(installed),
                    "; ".join(x.name for x in files), "; ".join(hashlib.sha256(x.read_bytes()).hexdigest() for x in files)))
with (out / "npm-license-inventory.csv").open("w", encoding="utf-8", newline="") as file:
    writer = csv.writer(file)
    writer.writerow(("package_path","version","locked_license","installed_license","dev_only","optional","installed"))
    writer.writerows(inventory)
buf = io.StringIO(newline="")
writer = csv.writer(buf)
writer.writerow(("package_path","version","locked_license","installed","notice_files","notice_sha256_in_same_order"))
writer.writerows(runtime)
notices["INVENTORY.csv"] = buf.getvalue().encode()
notices["READ-ME.txt"] = ("Exact root license/notice files from npm packages installed with npm ci; "
                         "non-dev lock entries included conservatively. Optional uninstalled runtime entries "
                         "are marked in INVENTORY.csv. This is not a final package SBOM or legal opinion. "
                         "KaTeX font OFL notice is included separately in the ContextMD source and bundle.\n").encode()
with zipfile.ZipFile(out / "upstream-notices/npm-runtime-licenses.zip", "w") as archive:
    for path, content in sorted(notices.items()):
        item = zipfile.ZipInfo(path, date_time=(1980, 1, 1, 0, 0, 0))
        item.compress_type = zipfile.ZIP_DEFLATED
        archive.writestr(item, content)
print("npm lock entries:", len(inventory), "runtime entries:", len(runtime),
      "installed:", sum(row[3] for row in runtime), "notice files:", len(notices) - 2)
