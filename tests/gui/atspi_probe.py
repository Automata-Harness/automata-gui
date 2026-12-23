"""AT-SPI accessible-tree probe for the pure-Rust automata-gui."""

import json
import sys
import time

import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi  # noqa: E402


def collect(node, out, depth=0):
    if depth > 12 or len(out) > 2500:
        return
    try:
        role = node.get_role_name()
        name = node.get_name() or ""
    except Exception:
        return
    out.append({"role": role, "name": name})
    try:
        count = min(node.get_child_count(), 500)
    except Exception:
        count = 0
    for index in range(count):
        try:
            child = node.get_child_at_index(index)
        except Exception:
            continue
        if child is not None:
            collect(child, out, depth + 1)


def main():
    deadline = (
        time.time() + float(sys.argv[1]) if len(sys.argv) > 1 else time.time() + 10
    )
    seen = []
    while time.time() < deadline:
        desktop = Atspi.get_desktop(0)
        apps = []
        for index in range(desktop.get_child_count()):
            app = desktop.get_child_at_index(index)
            if app is None:
                continue
            name = app.get_name() or ""
            apps.append(name)
            if "automata" in name.lower():
                nodes = []
                collect(app, nodes)
                texts = [item["name"] for item in nodes if item["name"]]
                roles = sorted({item["role"] for item in nodes})
                matched = [
                    item
                    for item in nodes
                    if item["name"]
                    in {
                        "Sessions",
                        "Inspector",
                        "Send",
                        "Commands",
                        "Context",
                        "REPL",
                        "Run",
                        "Plugins",
                    }
                ]
                if matched and any(
                    item["role"]
                    in {"push button", "button", "text", "text frame", "entry"}
                    for item in nodes
                ):
                    print(
                        json.dumps(
                            {
                                "app": name,
                                "roles": roles,
                                "matched": [m["name"] for m in matched],
                                "nodes": len(nodes),
                                "sample": texts[:40],
                            }
                        )
                    )
                    sys.exit(0)
        time.sleep(0.2)
    print(json.dumps({"error": "Automata AT-SPI application not found", "apps": apps}))
    sys.exit(1)


if __name__ == "__main__":
    main()
