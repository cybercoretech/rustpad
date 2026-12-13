#!/usr/bin/env python3
"""Example rustpad external plugin.

Reads one JSON request from stdin and writes one JSON reply to stdout.
"""
import json
import sys

request = json.load(sys.stdin)
text = request.get("text", "")

json.dump(
    {
        "text": text.upper(),
        "message": f"Shouted {len(text)} characters in {request.get('command')}",
    },
    sys.stdout,
)
