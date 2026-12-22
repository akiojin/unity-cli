"""Export a completed BulletHell run and print per-condition bot success rates."""

import gzip
import json
import subprocess
import sys
from pathlib import Path


def call(tool, **args):
    result = subprocess.check_output([
        "unity-cli", "--target", "player", "--output", "json", *sys.argv[2:],
        "raw", "bullet_agent_" + tool, "--json", json.dumps(args),
    ])
    return json.loads(result)["data"]


def main():
    report = call("results")
    if report["running"]:
        sys.exit("Trial in progress. Collect after completion or stop.")
    folder = Path(sys.argv[1])
    folder.mkdir(parents=True, exist_ok=False)
    (folder / "summary.json").write_text(json.dumps(report, indent=2) + "\n")
    for trial in report["trials"]:
        index = trial["index"]
        with gzip.open(folder / f"trial-{index}.jsonl.gz", "wt") as stream:
            offset = 0
            while offset is not None:
                page = call("trace", trial=index, offset=offset)
                if (page["constraints"] != report["constraints"]
                        or page["total"] != trial["frames"]
                        or any(page[k] != trial[k] for k in ("index", "delayFrames", "seed", "outcome"))):
                    sys.exit("Run changed during collection")
                stream.write(json.dumps(page, separators=(",", ":")) + "\n")
                offset = page["nextOffset"]

    print(report["mode"], report["constraints"]["scope"])
    print("Delay (frames) | Bot successes / completed | Bot success rate")
    print("---: | ---: | ---:")
    for row in report["rates"]:
        rate = row["successRate"]
        value = "—" if rate is None else f"{rate:.1%}"
        print(f'{row["delayFrames"]} | {row["successes"]} / {row["completed"]} | {value}')
    if report["runError"]:
        sys.exit(report["runError"])


if __name__ == "__main__":
    if len(sys.argv) < 2:
        sys.exit("Usage: collect.py NEW_DIRECTORY [--port PORT]")
    main()
