"""Compare the six TraceProbe reports against the predeclared #680 trial limits."""

import json
import math
import sys
from pathlib import Path

CONDITIONS = ("nonbundled", "disabled", "idle", "input", "trace", "capture")
LIMITS = dict(p50=1, p95=2, p99=4, hitches=2, gc=1, input95=2)


def percentile(samples, p):
    return sorted(samples)[math.ceil(len(samples) * p) - 1] if samples else None


def measure(folder, name):
    report = json.loads((folder / f"{name}.json").read_text())
    times = report["intervals"]
    expected = 60 if name in ("input", "trace", "capture") else 0
    delays = report["delays"][:report["inputs"]]
    if (report["name"] != name or len(times) != 600 or report["inputs"] != expected
            or len(delays) != expected or any(not math.isfinite(x) or x <= 0 for x in times)
            or any(not math.isfinite(x) or x < 0 for x in delays)):
        raise ValueError(f"Incomplete or invalid sample for {name}")
    return dict(p50=percentile(times, .50), p95=percentile(times, .95),
                p99=percentile(times, .99), hitches=sum(t > 33.333333 for t in times),
                gc=report["gc"], input95=percentile(delays, .95))


def compare(folder):
    metrics = {name: measure(folder, name) for name in CONDITIONS}
    result = {}
    for name, row in metrics.items():
        delta = {}
        for key, value in row.items():
            if value is None:
                continue
            if name == "nonbundled":
                # Separate build comparison. Positive means bundling increased the cost.
                delta[key] = metrics["disabled"][key] - value
            else:
                baseline = "input" if key == "input95" else "disabled"
                delta[key] = value - metrics[baseline][key]
        result[name] = dict(metrics=row, delta=delta,
                            exceeded=[k for k, v in delta.items() if v > LIMITS[k]])
    return result


if __name__ == "__main__":
    print(json.dumps(compare(Path(sys.argv[1])), indent=2, allow_nan=False))
