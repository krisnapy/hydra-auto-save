"""Sign the SHA-256 digests from completed installer workflows."""
import argparse
import base64
import json
from pathlib import Path
import re
import subprocess
import tempfile

root = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument("channel", choices=("alpha", "stable"))
parser.add_argument("--empty", action="store_true")
parser.add_argument("--windows-run", type=int)
parser.add_argument("--linux-run", type=int)
parser.add_argument("--hashes", nargs="+", metavar="SHA256")
args = parser.parse_args()
output = root / "updates" / (args.channel + ".json")
if args.empty:
    if args.channel != "stable" or output.exists():
        parser.error("Only an uninitialized stable channel may be empty")
    payload = "stable empty"
else:
    version = json.loads((root / "aether-launcher/tauri.conf.json").read_text())["version"]
    if args.channel == "stable" and "-" in version:
        parser.error("Prerelease cannot be stable")
    count = int(bool(args.windows_run)) + 2 * int(bool(args.linux_run))
    if not count or len(args.hashes or []) != count or not all(
        re.fullmatch("[a-f0-9]{64}", value) and value != "0" * 64 for value in args.hashes
    ):
        parser.error("Supply run IDs and matching hashes in NSIS, AppImage, pacman order")
    hashes = list(args.hashes)
    if not args.windows_run:
        hashes.insert(0, "0" * 64)
    if not args.linux_run:
        hashes.extend(["0" * 64] * 2)
    payload = " ".join([args.channel, version, *hashes])

key = Path.home() / ".config/aether-release/ed25519.pem"
with tempfile.TemporaryDirectory() as tmp:
    data = Path(tmp) / "manifest"
    data.write_bytes(payload.encode())
    signature = subprocess.check_output([
        "openssl", "pkeyutl", "-sign", "-inkey", key, "-rawin", "-in", data
    ])
    sig = Path(tmp) / "signature"
    sig.write_bytes(signature)
    subprocess.run([
        "openssl", "pkeyutl", "-verify", "-pubin", "-inkey",
        root / "aether-launcher/update-public.pem", "-rawin", "-in", data, "-sigfile", sig
    ], check=True)
if not args.empty:
    output = root / "updates/candidate.json"
output.write_text(json.dumps({"payload": payload, "signature": base64.b64encode(signature).decode()}, indent=2) + "\n")
if not args.empty:
    request = dict(channel=args.channel, windows=args.windows_run, linux=args.linux_run)
    publish = root / "updates/publish.json"
    if publish.exists():
        previous = json.loads(publish.read_text())
        history = previous.get("linux_history", {})
        if previous.get("linux"):
            history[previous["channel"]] = previous["linux"]
        request["linux_history"] = history
        if args.linux_run and history.get(args.channel) != args.linux_run:
            request["previous_linux"] = history.get(args.channel)
    publish.write_text(json.dumps(request, indent=2) + "\n")
