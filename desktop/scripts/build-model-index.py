"""Build the offline name index from Google's UTF-16 supported_devices.csv."""
import csv
import json
import re
import sys
from collections import defaultdict
from pathlib import Path

groups = defaultdict(set)
with Path(sys.argv[1]).open(encoding="utf-16", newline="") as source:
    rows = csv.DictReader(source)
    for row in rows:
        # ADB replaces spaces and some punctuation in model fields with underscores.
        model = re.sub(r"[ _-]+", "-", row["Model"].strip().lower())
        brand, name = row["Retail Branding"].strip(), row["Marketing Name"].strip()
        if model:
            groups[model].add((brand, name))
entries = {}
for model, matches in sorted(groups.items()):
    if len(matches) == 1:
        brand, name = next(iter(matches))
        if name:
            entries[model] = [brand, name]
out = Path(__file__).resolve().parents[1] / "frontend/models/names.js"
with out.open("w", encoding="utf-8") as file:
    file.write("// Generated from Google's supported_devices.csv by build-model-index.py\n")
    file.write("const modelNames = new Map([\n")
    for model, value in entries.items():
        file.write(json.dumps([model, value], ensure_ascii=True, separators=(",", ":")) + ",\n")
    file.write("]);\n")
print(len(entries), "unambiguous model keys")
