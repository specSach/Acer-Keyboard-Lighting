"""Verify exact catalog coverage, including repeated placeholders."""
import json
from pathlib import Path
import re
import sys

src = Path(__file__).resolve().parents[1] / "src"
keys = sorted({json.loads(s) for f in src.glob("*.qml")
               for s in re.findall(r'qsTr\(("(?:[^"\\]|\\.)*")', f.read_text())})
for language in ["en", "ru"]:
    path = src / "i18n" / f"{language}.json"
    if "--sync" in sys.argv:
        old = json.loads(path.read_text()) if path.exists() else {}
        data = {s: s if language == "en" else old.get(s, "") for s in keys}
        path.write_text(json.dumps(data, ensure_ascii=False, indent=4) + "\n")
    data = json.loads(path.read_text())
    assert set(keys) == data.keys(), set(keys) ^ data.keys()
    for source, translation in data.items():
        assert translation.strip() and (language != "en" or source == translation), source
        assert sorted(re.findall(r"%\d+", source)) == sorted(re.findall(r"%\d+", translation)), source
print(f"Verified {len(keys)} messages in both catalogs")
