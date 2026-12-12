// S0 の計測の補助: 指定した pid の窓の一覧（窓 ID・階層・画面上か・位置と大きさ）を JSON で出す。
// `screencapture -l <窓ID>` でその窓だけを撮るために使う。他の窓の情報は出さない。
// ビルド: swiftc -O spikes/winlist.swift -o $TMPDIR/winlist ／ 使い方: winlist <pid>
import CoreGraphics
import Foundation

let pid = Int32(CommandLine.arguments.dropFirst().first ?? "") ?? -1
let list = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as? [[String: Any]] ?? []
var out: [[String: Any]] = []
for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid {
    out.append([
        "id": w[kCGWindowNumber as String] ?? -1,
        "layer": w[kCGWindowLayer as String] ?? -1,
        "onscreen": w[kCGWindowIsOnscreen as String] ?? false,
        "bounds": w[kCGWindowBounds as String] ?? [:],
    ])
}
let data = try JSONSerialization.data(withJSONObject: out)
print(String(data: data, encoding: .utf8) ?? "[]")
