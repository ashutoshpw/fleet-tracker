#!/usr/bin/env python3
"""Joins the harness fixtures (inputs) with Traccar's recorded output into crates/protocols/vectors.

Usage: build-vectors.py <harness/fixtures/protocols> <golden output directory>

The golden output comes from harness/fixtures/golden/java, extended to record replies on a channel.
"""
import json
import os
import sys

fixtures, golden = sys.argv[1:3]
out_dir = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "vectors")


def value(arg):
    if arg.get("type") == "long" and isinstance(arg.get("value"), str):
        return int(arg["value"])
    return arg.get("value")


def convert_input(item):
    kind = item["type"]
    if kind == "binary":
        return {"type": "binary", "hex": item["hex"]}
    if kind == "buffer":
        return {"type": "binary", "hex": item["hex"]}
    if kind == "text":
        return {"type": "text", "text": item["text"]}
    if kind == "http":
        body = item.get("body") or {}
        return {"type": "http", "method": item["method"], "uri": item["url"],
                "headers": item.get("headers") or [], "hex": body.get("hex", "")}
    if kind == "httpResponse":
        return {"type": "httpResponse", "hex": item["body"]["hex"]}
    if kind == "mqtt":
        fields = item["fields"]
        if item["message"] == "connect":
            return {"type": "mqttConnect", "clientId": value(fields["clientId"])}
        return {"type": "mqttPublish", "topic": value(fields.get("topicName", {})) or "",
                "packetId": value(fields.get("messageId", {})) or 0, "hex": fields["payload"]["hex"]}
    if kind == "command":
        command = item["command"]
        attributes = {a["key"]: value(a["value"]) for a in command["attributes"]}
        return {"type": "command", "command": {"deviceId": value(command.get("deviceId", {})) or 0, "type": value(command["type"]),
                                               "attributes": attributes}}
    raise ValueError(kind)


def convert_handler(handler):
    args = [value(a) for a in handler["args"] if a.get("type") != "null" and "mock" not in a]
    return {"class": handler["class"], "args": args}


recorded_at = int(os.path.getmtime(os.path.join(golden, "gt06.json")) * 1000)
total = 0
for name in sorted(os.listdir(fixtures)):
    with open(os.path.join(fixtures, name)) as file:
        source = json.load(file)
    with open(os.path.join(golden, name)) as file:
        results = {c["index"]: c for c in json.load(file)["cases"]}
    applied = {}
    lines = []
    for case in source["cases"]:
        if case["test"].get("disabled"):
            continue
        result = results[case["index"]]
        session = case["handler"]["session"]
        seen = applied.setdefault(session, [0, 0])
        config, stubs = case.get("config") or [], case.get("stubs") or []
        pipeline = [h for h in case.get("pipeline") or [case["handler"]] if not h.get("mock")]
        item = {"index": case["index"], "test": "%s:%s" % (case["test"]["class"], case["source"]["line"]),
                "session": session, "kind": case["kind"], "handlers": [convert_handler(h) for h in pipeline]}
        changes = [{"name": c["method"], "value": value(c["args"][0])} for c in config[seen[0]:]]
        if changes:
            item["set"] = changes
        changes = [{"name": s["method"], "value": value(s["returns"])} for s in stubs[seen[1]:]]
        if changes:
            item["stubs"] = changes
        applied[session] = [len(config), len(stubs)]
        item["input"] = convert_input(case["input"])
        output = result.get("result") or {"error": result.get("error", result.get("skipped"))}
        for position in output.get("positions") or []:
            position.pop("id", None)
        item["output"] = output
        lines.append(json.dumps(item, ensure_ascii=False, separators=(",", ":")))
        total += 1
    with open(os.path.join(out_dir, name), "w") as file:
        file.write('{"source":"Traccar 6.18.1, Apache License 2.0","recordedAt":%d,"cases":[\n' % recorded_at)
        file.write(",\n".join(lines))
        file.write("\n]}\n")
print(total, "cases")
