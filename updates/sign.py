"""Sign the SHA-256 digests from the two completed installer workflows."""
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
parser.add_argument("--hashes", nargs=3, metavar=("NSIS", "APPIMAGE", "PACMAN"))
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
    if not args.windows_run or not args.linux_run or not args.hashes or not all(
        re.fullmatch("[a-f0-9]{64}", value) for value in args.hashes
    ):
        parser.error("Both run IDs and all three SHA-256 digests are required")
    payload = " ".join([args.channel, version, *args.hashes])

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
        if previous["channel"] == args.channel:
            request["previous_linux"] = previous["linux"]
    publish.write_text(json.dumps(request, indent=2) + "\n")
