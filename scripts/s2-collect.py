#!/usr/bin/env python3
"""S2 の立ち会いで結果を集める（docs/steps/S2-handson.md）。標準ライブラリだけで動く。

  scripts/s2-collect.py sample [--secs 60] [--interval 10] [--pid N] [--out FILE]
      常駐中の terahid のメモリ（phys_footprint・RSS）と CPU 時間の増分を測る。
  scripts/s2-collect.py report [--dir DIR] [--file STATS.json] [--samples FILE]
      終了時に terahid が書いた統計（stats-*.json）を、PLAN §11.1 の上限と並べて表にする。
  scripts/s2-collect.py others
      Karabiner-Elements・BetterTouchTool・BetterMouse が動いているかを、プロセス名だけで確かめる。

個人の入力内容は扱わない: 読むのは terahid の統計（種別ごとの件数・処理時間・状態）と、ps・footprint の数値だけ。
打った文字・押したキーの種類・アプリ名は、terahid 自身がそもそも記録しない。
"""
import argparse
import glob
import json
import os
import re
import subprocess
import sys
import time

DEFAULT_DIR = os.path.expanduser("~/Library/Logs/terahid")
# PLAN §11.1 の上限
LIMITS = {
    "callback_p99_ns": 1_000_000,  # コールバック p99 ≤ 1 ms
    "footprint_mb": 40.0,  # 常駐 phys_footprint ≤ 40 MB
    "cpu_idle_secs_per_10s": 0.05,  # 無操作 10 秒で 0.05 秒未満
}


def run(cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.TimeoutExpired):
        return ""


def find_pid(explicit):
    if explicit:
        return explicit
    out = run(["pgrep", "-x", "terahid"]).split()
    return int(out[0]) if out else None


def parse_cpu_time(text):
    """ps の TIME（[[dd-]hh:]mm:ss.ss）を秒にする。"""
    text = text.strip()
    days = 0
    if "-" in text:
        d, text = text.split("-", 1)
        days = int(d)
    parts = [float(x) for x in text.split(":")]
    secs = 0.0
    for p in parts:
        secs = secs * 60 + p
    return days * 86400 + secs


def footprint_mb(pid):
    """`footprint <pid>` の Footprint（phys_footprint）を MB で返す。読めなければ None。"""
    out = run(["footprint", str(pid)])
    m = re.search(r"Footprint:\s*([\d.]+)\s*(KB|MB|GB|B)", out)
    if not m:
        return None
    value, unit = float(m.group(1)), m.group(2)
    return value * {"B": 1 / 1048576, "KB": 1 / 1024, "MB": 1, "GB": 1024}[unit]


def sample_once(pid):
    ps = run(["ps", "-o", "rss=,time=", "-p", str(pid)]).split()
    if len(ps) < 2:
        return None
    return {
        "t": time.time(),
        "rss_mb": int(ps[0]) / 1024,
        "cpu_secs": parse_cpu_time(ps[1]),
        "footprint_mb": footprint_mb(pid),
    }


def cmd_sample(args):
    pid = find_pid(args.pid)
    if not pid:
        print("terahid が動いていません（pgrep -x terahid が空）", file=sys.stderr)
        return 1
    rows = []
    end = time.time() + args.secs
    while True:
        row = sample_once(pid)
        if row is None:
            print("terahid が終了しました", file=sys.stderr)
            break
        rows.append(row)
        print(json.dumps(row), flush=True)
        if time.time() + args.interval > end:
            break
        time.sleep(args.interval)
    if len(rows) >= 2:
        span = rows[-1]["t"] - rows[0]["t"]
        cpu = rows[-1]["cpu_secs"] - rows[0]["cpu_secs"]
        per10 = cpu / span * 10 if span > 0 else 0.0
        fps = [r["footprint_mb"] for r in rows if r["footprint_mb"] is not None]
        summary = {
            "pid": pid,
            "span_secs": round(span, 1),
            "cpu_secs_per_10s": round(per10, 4),
            "footprint_mb_max": round(max(fps), 1) if fps else None,
            "rss_mb_max": round(max(r["rss_mb"] for r in rows), 1),
        }
        print("summary " + json.dumps(summary))
        if args.out:
            with open(args.out, "w") as f:
                json.dump({"rows": rows, "summary": summary}, f)
    return 0


def latest_stats(directory):
    files = sorted(glob.glob(os.path.join(directory, "stats-*.json")), key=os.path.getmtime)
    return files[-1] if files else None


def mark(ok):
    return "OK" if ok else "要確認"


def cmd_report(args):
    path = args.file or latest_stats(args.dir)
    if not path or not os.path.exists(path):
        print(f"統計がありません: {path or args.dir}/stats-*.json（terahid を終了すると書かれます）", file=sys.stderr)
        return 1
    with open(path) as f:
        s = json.load(f)
    cb, c, hid = s["callback_ns"], s["counters"], s["hid_latency_us"]
    lines = [f"## S2 の結果（{os.path.basename(path)}）", ""]
    lines += [
        f"- 版: {s['version']} / 実行 {s['duration_secs']:.0f} 秒 / 終了の理由: {s['exit_reason']} / 最後の状態: {s['final_mode']}",
        f"- 入力フック: {s['input']} / 引数: {json.dumps(s['args'])}",
        f"- 許可: 入力監視={s['permissions']['input_monitoring']} アクセシビリティ={s['permissions']['accessibility']}",
        f"- 設定: {s['config']}",
        "",
        "| 項目 | 値 | 基準 | 判定 |",
        "|---|---|---|---|",
    ]
    p99 = cb["p99_ns"]
    lines.append(
        f"| コールバック（規則の評価込み） 件数 | {cb['count']} | 数百以上（普通に使った場合） | {mark(cb['count'] >= 200)} |"
    )
    lines.append(
        f"| コールバック p50 / p99 / 最大 | {cb['p50_ns'] / 1000:.1f} / {p99 / 1000:.1f} / {cb['max_ns'] / 1000:.1f} µs | p99 ≤ 1000 µs | {mark(p99 <= LIMITS['callback_p99_ns'])} |"
    )
    lines.append(f"| 1 ms を超えた回数 | {cb['over_budget']} | 少ないほどよい | 参考 |")
    lines.append(
        f"| 種別の件数 キー/ボタン/移動/スクロール | {c['kind_key']} / {c['kind_button']} / {c['kind_motion']} / {c['kind_scroll']} | 触った種別は 0 でない | 参考 |"
    )
    lines.append(
        f"| 規則の決定 apply / pass-through | {c['decision_apply']} / {c['decision_pass_through']} | dry-run（何も書き換えない） | 参考 |"
    )
    disabled = c["tap_disabled_timeout"] + c["tap_disabled_user_input"]
    lines.append(f"| OS にタップを無効化された回数 | {disabled}（timeout {c['tap_disabled_timeout']}・user input {c['tap_disabled_user_input']}） | 0 | {mark(disabled == 0)} |")
    lines.append(f"| 自分が合成したイベントの数（読み飛ばし） | {c['own_skipped']} | 0（S2 は合成しない） | {mark(c['own_skipped'] == 0)} |")
    lines.append(f"| 終了時に離した合成の押下 | {c['held_released_at_stop']} | 0 | {mark(c['held_released_at_stop'] == 0)} |")
    lines.append(
        f"| 機器の観測 開けた / 専有で失敗 / 許可で失敗 / 他 | {c['hid_opened']} / {c['hid_failed_exclusive_access']} / {c['hid_failed_permission']} / {c['hid_failed_other']} | 専有の失敗は Karabiner 等が握る機器 | 参考 |"
    )
    lines.append(
        f"| 機器の入力の遅れ（カーネル時刻→コールバック）p50 / p99 | {hid['p50_ns']} / {hid['p99_ns']} µs（{hid['count']} 件） | 小さい | 参考 |"
    )
    lines.append(f"| ホットキーの押下 | {c['hotkey_presses']} | 押した回数と一致 | 参考 |")
    proc = s["process"]
    lines.append(
        f"| 終了時の最大 RSS / CPU 時間（user+sys） | {proc['max_rss_bytes'] / 1048576:.1f} MB / {proc['cpu_user_secs'] + proc['cpu_system_secs']:.2f} 秒 | RSS は参考値 | 参考 |"
    )
    if args.samples and os.path.exists(args.samples):
        with open(args.samples) as f:
            sm = json.load(f)["summary"]
        fp = sm.get("footprint_mb_max")
        lines.append(
            f"| 常駐 phys_footprint（最大） | {fp} MB | ≤ {LIMITS['footprint_mb']:.0f} MB | {mark(fp is not None and fp <= LIMITS['footprint_mb'])} |"
        )
        lines.append(
            f"| CPU 時間 10 秒あたり | {sm['cpu_secs_per_10s']} 秒 | 無操作で < {LIMITS['cpu_idle_secs_per_10s']} 秒（操作中は参考） | 参考 |"
        )
    print("\n".join(lines))
    return 0


def cmd_others(_args):
    names = {
        "Karabiner-Elements": ["karabiner_grabber", "karabiner_console_user_server", "Karabiner-Menu", "Karabiner-Core-Service"],
        "BetterTouchTool": ["BetterTouchTool"],
        "BetterMouse": ["BetterMouse"],
        "Raycast": ["Raycast"],
    }
    ps = run(["ps", "-axo", "comm="])
    comm = [os.path.basename(line.strip()) for line in ps.splitlines()]
    for app, procs in names.items():
        running = [p for p in procs if any(p in c for c in comm)]
        print(f"{app}: {'動作中 (' + ', '.join(running) + ')' if running else '見当たらない'}")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    p = sub.add_parser("sample")
    p.add_argument("--secs", type=float, default=60)
    p.add_argument("--interval", type=float, default=10)
    p.add_argument("--pid", type=int)
    p.add_argument("--out")
    p.set_defaults(fn=cmd_sample)
    p = sub.add_parser("report")
    p.add_argument("--dir", default=DEFAULT_DIR)
    p.add_argument("--file")
    p.add_argument("--samples")
    p.set_defaults(fn=cmd_report)
    p = sub.add_parser("others")
    p.set_defaults(fn=cmd_others)
    args = parser.parse_args()
    sys.exit(args.fn(args))


if __name__ == "__main__":
    main()
