"""Sign the three desktop installers for publication as a GitHub release asset."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("key", "packages", "output"):
        parser.add_argument("--" + name, type=Path, required=True)
    parser.add_argument("--tag", required=True)
    args = parser.parse_args()
    if not re.fullmatch(r"v\d+\.\d+\.\d+(?:-r\d+)?", args.tag):
        parser.error("Expected a release tag such as v0.3.17-r12")
    public = subprocess.check_output(["openssl", "pkey", "-in", args.key,
                                      "-pubout", "-outform", "DER"])
    trusted = (Path(__file__).resolve().parents[1] / "assets/update-public-key.bin").read_bytes()
    if public[-32:] != trusted:
        parser.error("The signing key differs from the desktop trust key")
    packages = {}
    for os_name, suffix in (("macos","macos-universal.pkg"), ("windows","windows-setup-x64.exe"),
                            ("linux","linux-amd64.deb")):
        matches = list(args.packages.glob("OmniRecovery-*-"+suffix))
        if len(matches)!=1:
            parser.error("Expected one installer ending in " + suffix)
        file = matches[0]
        with file.open("rb") as stream:
            digest = hashlib.file_digest(stream, "sha256").hexdigest()
        packages[os_name] = {"name":file.name, "bytes":file.stat().st_size, "sha256":digest}
    data = json.dumps({"tag":args.tag,"packages":packages}, separators=(",", ":")).encode()
    with tempfile.TemporaryDirectory() as work:
        path = Path(work)/"payload.json"
        path.write_bytes(data)
        sig = subprocess.check_output(["openssl","pkeyutl","-sign","-rawin","-inkey",args.key,"-in",path])
    args.output.write_text(json.dumps({"payload":base64.b64encode(data).decode(),
                                      "signature":base64.b64encode(sig).decode()},indent=2)+"\n")

if __name__=="__main__":
    main()
