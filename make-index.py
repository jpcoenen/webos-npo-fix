"""Write the Homebrew Channel metadata for the exact published IPK."""
from pathlib import Path
import hashlib
import json
import sys

app = json.loads(Path("app/appinfo.json").read_text())
package = Path(sys.argv[1])
version = app["version"]
if package.name != f"{app['id']}_{version}_arm.ipk":
    raise ValueError("Unexpected package name")
repo = "jpcoenen/webos-npo-fix"
raw = f"https://raw.githubusercontent.com/{repo}/main"
source = f"https://github.com/{repo}"
icon = f"{raw}/app/largeIcon.png"
manifest = {
    **{k: app[k] for k in ("id", "version", "type", "title")},
    "appDescription": "Block Topspin analytics and prevent queue-related freezes in the official NPO Start app.",
    "iconUri": icon, "sourceUrl": source, "rootRequired": True,
    "ipkUrl": f"{source}/releases/download/v{version}/{package.name}",
    "ipkHash": {"sha256": hashlib.sha256(package.read_bytes()).hexdigest()},
    "ipkSize": package.stat().st_size,
}
index = {
    "paging": {"page": 1, "count": 1, "maxPage": 1, "itemsTotal": 1,
               "prevUrl": None, "nextUrl": None},
    "packages": [{
        "id": app["id"], "title": app["title"], "iconUri": icon,
        "manifestUrl": f"{raw}/homebrew/manifest.json", "manifest": manifest,
        "category": "utility", "shortDescription": manifest["appDescription"],
        "requirements": {"webosRelease": ">=4.0"},
    }],
}
Path("homebrew").mkdir(exist_ok=True)
for name, data in [("manifest", manifest), ("apps", index)]:
    Path(f"homebrew/{name}.json").write_text(json.dumps(data, indent=2) + "\n")
