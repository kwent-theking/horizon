#!/usr/bin/env python3
"""Time each server's own pregeneration on one Linux runner, sampling /proc."""
import json
import os
import queue
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
from collections import Counter
from pathlib import Path

ANSI = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
TICK = os.sysconf("SC_CLK_TCK")
PAGE = os.sysconf("SC_PAGE_SIZE")
SEED = "1337"
STEEL_START = "Preparing spawn area"
STEEL_DONE = re.compile(r"Spawn area prepared: (\d+) chunks in ([\d.]+)s \(([\d.]+) chunks/s\)")
SAMPLE_SECONDS = 0.1


def group_usage(pgid):
    """CPU seconds, resident bytes and thread names of one process group."""
    ticks, rss, threads = 0, 0, Counter()
    for entry in os.scandir("/proc"):
        if not entry.name.isdigit():
            continue
        try:
            fields = Path(entry.path, "stat").read_text().rsplit(")", 1)[1].split()
            if int(fields[2]) != pgid:
                continue
            ticks += int(fields[11]) + int(fields[12])
            rss += int(fields[21]) * PAGE
            for task in os.scandir(Path(entry.path, "task")):
                name = Path(task.path, "comm").read_text().strip()
                threads[re.sub(r"[-_ #]*\d+$", "", name)] += 1
        except (FileNotFoundError, ProcessLookupError):
            continue
    return ticks / TICK, rss, threads


class Server:
    def __init__(self, command, cwd, env=None):
        self.lines = []
        self.queue = queue.Queue()
        self.process = subprocess.Popen(
            command, cwd=cwd, env={**os.environ, **(env or {})}, stdin=subprocess.PIPE,
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, start_new_session=True)
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        for raw in self.process.stdout:
            line = ANSI.sub("", raw.decode("utf-8", "replace")).rstrip()
            self.lines.append(line)
            self.queue.put((time.monotonic(), line))
        self.queue.put((time.monotonic(), None))

    def send(self, text):
        try:
            self.process.stdin.write((text + "\n").encode())
            self.process.stdin.flush()
        except BrokenPipeError:
            pass

    def stop(self):
        started = time.monotonic()
        for method, action in (("stop", lambda: self.send("stop")),
                               ("SIGINT", lambda: os.killpg(self.process.pid, signal.SIGINT)),
                               ("SIGKILL", lambda: os.killpg(self.process.pid, signal.SIGKILL))):
            if self.process.poll() is not None:
                break
            action()
            try:
                self.process.wait(timeout=90)
                break
            except subprocess.TimeoutExpired:
                continue
        else:
            method = "unkillable"
        return method, round(time.monotonic() - started, 2), self.process.poll()

    def save_log(self, path):
        lines = self.lines
        if len(lines) > 300:
            lines = lines[:100] + [f"... {len(lines) - 200} lines cut ..."] + lines[-100:]
        path.write_text("\n".join(line[:300] for line in lines) + "\n")


def replace_once(path, pattern, replacement):
    text, count = re.subn(pattern, replacement, path.read_text(), count=1, flags=re.M)
    if not count:
        raise SystemExit(f"{path.name}: no match for {pattern}")
    path.write_text(text)


def run_steel(arm, side, threads, work, log, timeout):
    shutil.copytree(arm["config"], work / "config")
    replace_once(work / "config/worlds.toml", r'^seed = .*$', f'seed = "{SEED}"')
    replace_once(work / "config/config.toml", r'^online_mode = .*$', "online_mode = false")
    replace_once(work / "config/config.toml", r'^chunk_generation = .*$', f"chunk_generation = {threads}")
    server = Server([arm["binary"]], work, {"PREGEN_SIZE": str(side)})
    record = {"ok": False}
    start = done = None
    peak, samples, names = 0, [], Counter()
    deadline = time.monotonic() + timeout
    try:
        while time.monotonic() < deadline and done is None:
            try:
                at, line = server.queue.get(timeout=SAMPLE_SECONDS)
            except queue.Empty:
                at, line = time.monotonic(), ""
            if line is None:
                record["error"] = f"server exited {server.process.wait()} before done"
                break
            if start is None and STEEL_START in line:
                start = (at, group_usage(server.process.pid)[0])
            match = STEEL_DONE.search(line)
            if match:
                done = (at, group_usage(server.process.pid)[0], match)
            if start and done is None and (not samples or time.monotonic() - samples[-1][0] >= SAMPLE_SECONDS):
                _, rss, found = group_usage(server.process.pid)
                samples.append((time.monotonic(), rss))
                peak = max(peak, rss)
                names |= found
        if start and done:
            wall = done[0] - start[0]
            chunks = int(done[2][1])
            record.update(
                ok=chunks == side * side, chunks=chunks, wall_s=round(wall, 3),
                chunks_per_s=round(chunks / wall, 1), server_wall_s=float(done[2][2]),
                server_chunks_per_s=float(done[2][3]), cpu_s=round(done[1] - start[1], 1),
                peak_rss_mib=round(peak / 2**20), mean_rss_mib=round(sum(r for _, r in samples) / max(len(samples), 1) / 2**20),
                threads_by_name=dict(sorted(names.items())), done_line=done[2][0])
        elif "error" not in record:
            record["error"] = "timeout or no start line"
    finally:
        record["stop_method"], record["stop_s"], record["exit_code"] = server.stop()
        server.save_log(log)
    saves = [p for p in work.rglob("*") if p.is_file() and "saves" in p.parts]
    record["saved_files"] = len(saves)
    record["saved_mib"] = round(sum(p.stat().st_size for p in saves) / 2**20, 1)
    return record


def probe_console(arm, work, log):
    """Start a server only to read what its console says it can do."""
    subprocess.run([arm["binary"], "--init-settings"], cwd=work, timeout=120, check=True)
    replace_once(work / "pumpkin.toml", r'^seed = .*$', f'seed = "{SEED}"')
    replace_once(work / "pumpkin.toml", r'^online_mode = .*$', "online_mode = false")
    server = Server([arm["binary"]], work)
    deadline = time.monotonic() + 180
    while time.monotonic() < deadline and not any("Server is now running" in line for line in server.lines):
        if server.process.poll() is not None:
            break
        time.sleep(0.5)
    for command in ("help", "help 2", "help 3", "help 4", "help 5", "help 6", "help 7", "help 8", "help 9",
                    "help pumpkin", "help pregen", "pumpkin", "version"):
        server.send(command)
        time.sleep(1)
    method, seconds, code = server.stop()
    server.save_log(log)
    return {"stop_method": method, "exit_code": code,
            "pregen_lines": [line for line in server.lines if re.search("pre-?gen", line, re.I)]}


def machine():
    cpu = Path("/proc/cpuinfo").read_text()
    return {
        "cpu": re.search(r"model name\s*:\s*(.*)", cpu)[1],
        "logical_cpus": len(os.sched_getaffinity(0)),
        "physical_cores_reported": int(re.search(r"cpu cores\s*:\s*(\d+)", cpu)[1]),
        "mem_total_gib": round(int(re.search(r"MemTotal:\s*(\d+)", Path("/proc/meminfo").read_text())[1]) / 2**20, 1),
    }


def main():
    params = json.loads(Path(sys.argv[1]).read_text())
    arms = json.loads(Path(sys.argv[2]).read_text())
    out = Path(sys.argv[3])
    (out / "logs").mkdir(parents=True, exist_ok=True)
    scratch = out.parent / "chunkbench-worlds"
    result = {"seed": SEED, "machine": machine(), "params": params, "arms": arms, "runs": []}
    threads = result["machine"]["logical_cpus"]
    result["chunk_generation_threads"] = threads
    for name, arm in arms.items():
        if arm["kind"] == "probe":
            work = scratch / name
            work.mkdir(parents=True)
            result[name] = probe_console(arm, work, out / "logs" / f"{name}.log")
            shutil.rmtree(work)
    timed = [name for name, arm in arms.items() if arm["kind"] == "steel"]
    for radius in params["radius"]:
        side = 2 * (radius // 16) + 1
        for round_number in range(params["rounds"]):
            shift = round_number % len(timed)
            for name in timed[shift:] + timed[:shift]:
                work = scratch / f"{name}-{side}-{round_number}"
                work.mkdir(parents=True)
                os.sync()
                time.sleep(5)
                record = run_steel(arms[name], side, threads, work,
                                   out / "logs" / f"{name}-{side}-{round_number + 1}.log", params["timeout_s"])
                record = {"arm": name, "radius": radius, "side": side, "round": round_number + 1, **record}
                result["runs"].append(record)
                print(json.dumps(record), flush=True)
                shutil.rmtree(work)
                (out / "results.json").write_text(json.dumps(result, indent=1) + "\n")
    columns = ("arm", "side", "round", "ok", "chunks", "wall_s", "chunks_per_s", "server_chunks_per_s",
               "cpu_s", "peak_rss_mib", "mean_rss_mib", "stop_s", "stop_method", "saved_mib")
    table = ["|" + "|".join(columns) + "|", "|" + "---|" * len(columns)]
    table += ["|" + "|".join(str(run.get(c, "")) for c in columns) + "|" for run in result["runs"]]
    summary = json.dumps(result["machine"]) + "\n\n" + "\n".join(table) + "\n"
    print(summary)
    with open(os.environ.get("GITHUB_STEP_SUMMARY", os.devnull), "a") as stream:
        stream.write(summary)
    if not result["runs"] or not all(run["ok"] for run in result["runs"]):
        raise SystemExit("some runs failed")


if __name__ == "__main__":
    main()
