"""Anchor sends one JSON message per line on stdin. Print one per line to reply."""

import json
import sys


def show(count):
    tree = {"type": "vstack", "children": [
        {"type": "metric", "label": "Pressed", "value": str(count), "unit": "times"},
        {"type": "button", "id": "press", "label": "Press me", "tone": "primary"},
    ]}
    print(json.dumps({"type": "ui", "tree": tree}), flush=True)


count = 0
show(count)
for line in sys.stdin:
    if json.loads(line).get("action_id") == "press":
        count += 1
        show(count)
