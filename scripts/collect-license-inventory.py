"""Collect actual packaged notices from resolved Cargo metadata and npm lock.
Developer-only tool, not a ContextMD runtime. SPDX-License-Identifier: GPL-3.0-only.
Missing texts are reported, never synthesized as author-provided notices.
"""
import argparse
import json
import pathlib
import re
import shutil
import csv
import zipfile

p = argparse.ArgumentParser()
p.add_argument("--cargo", action="append", required=True)
p.add_argument("--extra", type=pathlib.Path)
p.add_argument("--output", type=pathlib.Path, required=True)
p.add_argument("--include-npm", action="store_true")
args = p.parse_args()
root = pathlib.Path.cwd()
out = args.output.resolve()
stage = out.parent / (out.stem + "-files")
stage.mkdir(exist_ok=False)
pattern = re.compile(r"^(licen[cs]e|copying|notice|unlicense|copyright)([._ -].*)?$", re.I)
rows = []

def copy_package(kind, name, version, declared, source, extra=None, explicit=None):
    dest = stage / kind / (name.replace("/", "__") + "-" + version)
    dest.mkdir(parents=True, exist_ok=True)
    files = []
    for item in source.iterdir():
        if item.is_file() and pattern.match(item.name):
            shutil.copyfile(item, dest / item.name)
            files.append(item.name)
    if explicit:
        item = (source / explicit).resolve()
        if item.is_file() and source.resolve() in item.parents and item.name not in files:
            shutil.copyfile(item, dest / item.name)
            files.append(item.name)
    if extra and extra.is_dir():
        for item in extra.iterdir():
            if item.is_file():
                shutil.copyfile(item,dest/item.name)
                files.append(item.name)
    rows.append((kind,name,version,declared,"; ".join(sorted(set(files))),"collected" if files else "text absent"))

cargo = {}
for path in args.cargo:
    for pkg in json.loads(pathlib.Path(path).read_text())["packages"]:
        if pkg.get("source"): cargo[(pkg["name"],pkg["version"])]=pkg
for (name,version),pkg in sorted(cargo.items()):
    source=pathlib.Path(pkg["manifest_path"]).parent
    extra=args.extra/(name+"-"+version) if args.extra else None
    copy_package("cargo",name,version,pkg.get("license") or pkg.get("license_file") or "unspecified",source,extra,pkg.get("license_file"))

if args.include_npm:
    npm=json.loads((root/"package-lock.json").read_text())["packages"]
    for path,record in sorted(npm.items()):
        if not path or not path.startswith("node_modules/"): continue
        source=root/path
        if not (source/"package.json").is_file():
            rows.append(("npm",path,record.get("version",""),record.get("license","optional/uninstalled"),"","not installed on this host"))
            continue
        package=json.loads((source/"package.json").read_text())
        name=package.get("name",path);version=package.get("version",record.get("version",""))
        copy_package("npm",name,version,str(package.get("license",record.get("license","unspecified"))),source)
with (stage/"INVENTORY.csv").open("w",encoding="utf-8",newline="") as f:
    writer=csv.writer(f)
    writer.writerow(["ecosystem","name","version","declared license","collected files","status"])
    writer.writerows(rows)
(stage/"READ-ME.txt").write_text(
    "Actual root license/notice files from resolved dependency packages; exact upstream license texts and provenance may be additionally included.\n"
    "This inventory includes build and optional dependencies conservatively; it is not proof that every component is linked or distributed.\n"
    "Rows marked 'text absent' or 'not installed on this host' must be investigated before formal distribution; a collected file is not a full legal conclusion.\n"
    "ContextMD remains GPL-3.0-only; upstream third-party licenses keep their own terms.\n",
    encoding="utf-8")
with zipfile.ZipFile(out,"w",zipfile.ZIP_DEFLATED) as z:
    for path in sorted(stage.rglob("*")):
        if path.is_file(): z.write(path,path.relative_to(stage))
print("inventory rows:",len(rows),"collected:",sum(r[-1]=="collected" for r in rows),"text absent:",sum(r[-1]=="text absent" for r in rows),"not installed:",sum(r[-1]=="not installed on this host" for r in rows))
for r in rows:
    if r[-1]=="text absent": print("Missing text:",r[:4])
