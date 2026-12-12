#!/usr/bin/env python3
"""S0 の計測の補助。GUI の試作（標準出力に JSON の行を出す）を起動して値を取る。

使い方: spikes/measure.py <候補名> <バイナリ> idle|open [回数] [出力の jsonl]
 - idle: 起動 → ready → 3 秒後に footprint・RSS → 60 秒の CPU 時間 → 終了
 - open: TERAHID_SPIKE_OPEN=1 で起動し、パネルの最初の描画までの時間・開いた後と閉じた後の footprint を取る
         （1 回目だけ、その窓だけを screencapture -l で撮る。画像は $SHOT_DIR に置く。確認後に消すこと）
合成の入力は送らない。試作のプロセスは必ず終了させる（atexit・finally）。
"""
import atexit, json, os, queue, re, signal, statistics, subprocess, sys, threading, time

SPAWNED = []
SCR = os.environ.get("SPIKE_SCR", os.path.join(os.environ.get("TMPDIR", "/tmp"), "terahid-spikes"))
WINLIST = os.path.join(SCR, "winlist")


def killall():
    for p in SPAWNED:
        if p.poll() is None:
            p.send_signal(signal.SIGTERM)
            try:
                p.wait(3)
            except subprocess.TimeoutExpired:
                p.kill()


atexit.register(killall)


def sh(*a):
    return subprocess.run(a, capture_output=True, text=True).stdout


def footprint(pid):
    """vmmap --summary の Physical footprint（現在値とピーク。MB）。"""
    out = sh("vmmap", "--summary", str(pid))
    conv = lambda m: float(m.group(1)) * {"K": 1 / 1024, "M": 1, "G": 1024}[m.group(2)] if m else None
    cur = re.search(r"Physical footprint:\s*([\d.]+)([KMG])", out)
    peak = re.search(r"Physical footprint \(peak\):\s*([\d.]+)([KMG])", out)
    return conv(cur), conv(peak)


def rss_mb(pid):
    v = sh("ps", "-o", "rss=", "-p", str(pid)).strip()
    return int(v) / 1024 if v else None


def cpu_s(pid):
    t = sh("ps", "-o", "cputime=", "-p", str(pid)).strip()
    if not t:
        return None
    parts = t.split(":")
    s = 0.0
    for x in parts:
        s = s * 60 + float(x)
    return s


def env_snapshot():
    idle = re.search(r'"HIDIdleTime" = (\d+)', sh("ioreg", "-c", "IOHIDSystem"))
    locked = "CGSSessionScreenIsLocked" in sh("ioreg", "-n", "Root", "-d1", "-a")
    return {
        "loadavg": [round(x, 2) for x in os.getloadavg()],
        "hid_idle_s": round(int(idle.group(1)) / 1e9, 1) if idle else None,
        "screen_locked": locked,
        "front_asn": sh("lsappinfo", "front").strip(),
    }


def spawn(binary, env_extra):
    env = dict(os.environ, **env_extra)
    t0 = time.monotonic()
    p = subprocess.Popen([binary], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True, env=env)
    SPAWNED.append(p)
    # 標準出力は別スレッドで読む（readline が次の行まで止まるので、待ち時間の上限が効かなくなるのを防ぐ）
    p.q = queue.Queue()

    def pump():
        for line in p.stdout:
            try:
                ev = json.loads(line)
            except ValueError:
                continue
            ev["_t"] = time.monotonic()
            p.q.put(ev)

    threading.Thread(target=pump, daemon=True).start()
    return p, t0


def read_events(p, until, timeout):
    """until(ev) が真になるか timeout 秒たつまで、JSON の行を集める。"""
    evs = []
    end = time.monotonic() + timeout
    while True:
        left = end - time.monotonic()
        if left <= 0:
            break
        try:
            ev = p.q.get(timeout=left)
        except queue.Empty:
            break
        evs.append(ev)
        if until(ev):
            break
    return evs


def stop(p):
    if p.poll() is None:
        p.send_signal(signal.SIGTERM)
        try:
            p.wait(3)
        except subprocess.TimeoutExpired:
            p.kill()


def run_idle(name, binary):
    snap = env_snapshot()
    p, t0 = spawn(binary, {"TERAHID_SPIKE_MAX_SECS": "150"})
    try:
        evs = read_events(p, lambda e: e.get("ev") == "ready", 30)
        ready = next((e for e in evs if e.get("ev") == "ready"), None)
        if not ready:
            return {"name": name, "mode": "idle", "error": "ready が来ない"}
        spawn_to_ready = (ready["_t"] - t0) * 1000
        time.sleep(3)
        fp, peak = footprint(p.pid)
        rss = rss_mb(p.pid)
        c0 = cpu_s(p.pid)
        time.sleep(60)
        c1 = cpu_s(p.pid)
        fp2, _ = footprint(p.pid)
        return {
            "name": name, "mode": "idle", "binary_mb": round(os.path.getsize(binary) / 1048576, 2),
            "spawn_to_ready_ms": round(spawn_to_ready, 1), "in_app_ready_ms": ready.get("ms_since_main"),
            "footprint_mb": fp, "footprint_peak_mb": peak, "rss_mb": round(rss, 1) if rss else None,
            "cpu_s_per_60s": round(c1 - c0, 2) if c0 is not None and c1 is not None else None,
            "footprint_after_60s_mb": fp2, "env": snap,
        }
    finally:
        stop(p)


def run_open(name, binary, shot_dir, allow_key):
    snap = env_snapshot()
    extra = {"TERAHID_SPIKE_OPEN": "1", "TERAHID_SPIKE_CLOSE_AFTER": "25" if shot_dir else "12", "TERAHID_SPIKE_MAX_SECS": "150"}
    # 利用者が操作中（HID の無操作が 15 秒未満）なら、パネルがキー入力を奪わない形で開く
    keyed = allow_key and (snap["hid_idle_s"] or 0) >= 15
    if not keyed:
        extra["TERAHID_SPIKE_NOKEY"] = "1"
    p, t0 = spawn(binary, extra)
    res = {"name": name, "mode": "open", "env": snap, "panel_takes_key": keyed}
    try:
        evs = read_events(p, lambda e: e.get("ev") == "overlay_ordered_front", 30)
        more = read_events(p, lambda e: False, 2.5)  # 描画のイベントを集める
        evs += more
        ready = next((e for e in evs if e.get("ev") == "ready"), {})
        res["in_app_ready_ms"] = ready.get("ms_since_main")
        for e in evs:
            if e.get("ev") == "first_draw":
                res[f"first_draw_{e['which']}_ms"] = e["ms"]
                res[f"{e['which']}_key"] = e.get("key")
                res[f"{e['which']}_app_active"] = e.get("app_active")
            if e.get("ev") == "next_frame":
                res[f"next_frame_{e['which']}_ms"] = e["ms"]
        res["front_asn_after_open"] = sh("lsappinfo", "front").strip()
        res["front_unchanged"] = res["front_asn_after_open"] == snap["front_asn"]
        if shot_dir and os.path.exists(WINLIST):
            wins = json.loads(sh(WINLIST, str(p.pid)) or "[]")
            res["windows"] = [{k: w[k] for k in ("id", "layer", "onscreen")} for w in wins]
            res["shot_t_after_open_s"] = round(time.monotonic() - t0, 1)
            for w in wins:
                if w.get("onscreen"):
                    f = os.path.join(shot_dir, f"{name}-{w['id']}.png")
                    subprocess.run(["screencapture", "-l", str(w["id"]), "-o", "-x", f], capture_output=True)
        res["footprint_opened_mb"], res["footprint_peak_mb"] = footprint(p.pid)
        res["rss_opened_mb"] = round(rss_mb(p.pid) or 0, 1)
        read_events(p, lambda e: e.get("ev") == "launcher_closed", 60)
        time.sleep(2)
        res["footprint_closed_mb"], _ = footprint(p.pid)
        return res
    finally:
        stop(p)


if __name__ == "__main__":
    name, binary, mode = sys.argv[1:4]
    n = int(sys.argv[4]) if len(sys.argv) > 4 else 1
    out = sys.argv[5] if len(sys.argv) > 5 else os.path.join(SCR, "results.jsonl")
    shot_dir = os.path.join(SCR, "shots")
    os.makedirs(shot_dir, exist_ok=True)
    for i in range(n):
        r = run_idle(name, binary) if mode == "idle" else run_open(name, binary, shot_dir if i == 0 else None, i == 0)
        r["run"] = i + 1
        print(json.dumps(r, ensure_ascii=False))
        with open(out, "a") as f:
            f.write(json.dumps(r, ensure_ascii=False) + "\n")
        time.sleep(2)
