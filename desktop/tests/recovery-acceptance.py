"""Exercise the installed CLI against disposable evidence with known original bytes."""
import argparse
import hashlib
import json
import platform
import re
import shlex
import struct
import subprocess
import sys
import tempfile
import uuid
import zlib
from datetime import datetime, timezone
from pathlib import Path


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check(ok, message):
    if not ok:
        raise ValueError(message)


def png(pixel):
    def chunk(kind, data):
        return (struct.pack(">I", len(data)) + kind + data
                + struct.pack(">I", zlib.crc32(kind + data)))

    header = struct.pack(">IIBBBBB", 1, 1, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(b"\0" + pixel)) + chunk(b"IEND", b""))


def deleted_volume(path, payload):
    # Unpartitioned FAT32 with two FATs, one-sector clusters and a root directory.
    clusters, reserved, fat_sectors = 65525, 32, 512
    sectors = reserved + 2 * fat_sectors + clusters
    root_offset = (reserved + 2 * fat_sectors) * 512
    boot = bytearray(512)
    boot[:11] = b"\xeb\x58\x90MSWIN4.1"
    struct.pack_into("<HBHB", boot, 11, 512, 1, reserved, 2)
    boot[21] = 0xf8
    struct.pack_into("<II", boot, 32, sectors, fat_sectors)
    struct.pack_into("<IHH", boot, 44, 2, 1, 6)
    boot[64], boot[66] = 0x80, 0x29
    boot[71:90] = b"OMNITEST   FAT32   "
    boot[510:] = b"\x55\xaa"
    info = bytearray(512)
    info[:4], info[484:488], info[488:496] = b"RRaA", b"rrAa", b"\xff" * 8
    info[510:] = boot[510:]

    def entry(name, cluster, length):
        record = bytearray(32)
        record[:11], record[11] = name, 0x20
        struct.pack_into("<HI", record, 26, cluster, length)
        return record

    with path.open("xb") as disk:
        def write_at(offset, data):
            disk.seek(offset)
            disk.write(data)

        def set_fat(cluster, value):
            for sector in (reserved, reserved + fat_sectors):
                write_at(sector * 512 + cluster * 4, struct.pack("<I", value))

        disk.truncate(sectors * 512)
        for sector in (0, 6):
            write_at(sector * 512, boot)
            write_at((sector + 1) * 512, info)
        for cluster, value in enumerate((0xffffff8, 0xfffffff, 0xfffffff, 0xfffffff, 0xfffffff)):
            set_fat(cluster, value)
        write_at(root_offset, entry(b"RECOVER PNG", 3, len(payload)))
        write_at(root_offset + 32, entry(b"OLD     TXT", 4, 6))
        write_at(root_offset + 512, payload)
        write_at(root_offset + 1024, b"before")
        # Delete both files. A new live file then reuses the second file's cluster.
        for index, cluster in enumerate((3, 4)):
            write_at(root_offset + index * 32, b"\xe5")
            set_fat(cluster, 0)
        set_fat(4, 0xfffffff)
        write_at(root_offset + 64, entry(b"CURRENT TXT", 4, 6))
        write_at(root_offset + 1024, b"reused")
    return root_offset


def run_suite(exe, root, include_engines):
    results = []

    def cli(*args, reject=False):
        proc = subprocess.run([str(exe), *map(str, args)], capture_output=True, timeout=180)
        if reject:
            check(proc.returncode != 0, f"{args[0]} unexpectedly succeeded")
            return
        check(proc.returncode == 0, f"{args[0]} exited {proc.returncode}: "
              + proc.stderr.decode(errors="replace")[-1500:])
        return json.loads(proc.stdout)

    payload = png(b"\x02\x04\x08")
    sha = digest(payload)
    image = root / "deleted.dd"
    offset = deleted_volume(image, payload)
    source_hash = digest(image.read_bytes())
    image_hash_args = ["--source-sha256", source_hash]
    blank = bytes(1024)
    raw = root / "capture-before.dd"
    raw.write_bytes(blank + payload + blank)
    raw_hash = digest(raw.read_bytes())
    dest = root / "results"
    dest.mkdir()

    def fat_recovery():
        listing = cli("undelete-fat32", image)
        check(listing["source_sha256"] == source_hash, "FAT32 source hash differs")
        entries = [(c["directory_entry_offset"], c["observed_short_name"]) for c in listing["candidates"]]
        check(entries == [(offset, "_ECOVER.PNG")], f"Unexpected FAT32 candidates: {entries}")
        output = dest / "restored.png"
        receipt = cli("recover-fat32", image, offset, output, *image_hash_args, "--expected-sha256", sha)
        check(receipt["matches_expected"] and receipt["sha256"] == sha and output.read_bytes() == payload,
              "Recovered bytes or receipt differs from original")

    def recovery_guards():
        for case, slot, source, expected in (("stale", offset + 32, source_hash, sha),
                                            ("source", offset, "0" * 64, sha),
                                            ("digest", offset, source_hash, "0" * 64)):
            output = dest / case
            cli("recover-fat32", image, slot, output, "--source-sha256", source,
                "--expected-sha256", expected, reject=True)
            check(not output.exists(), f"Rejected {case} left an output behind")
        existing = dest / "existing.png"
        existing.write_bytes(b"preserve")
        cli("recover-fat32", image, offset, existing, *image_hash_args, reject=True)
        check(existing.read_bytes() == b"preserve", "Replaced an existing file")

    def carving():
        report = cli("scan", raw)
        check(report["source_sha256"] == raw_hash, "Scan source hash differs")
        offsets = [(r["offset"], r["length"], r["sha256"]) for r in report["findings"]]
        check(offsets == [(len(blank), len(payload), sha)], "Scan missed or misplaced fixture")
        output = dest / "carved.png"
        cli("recover", raw, output, "--media", "png", "--offset", len(blank), "--length", len(payload),
            "--source-sha256", raw_hash, "--expected-sha256", sha)
        check(output.read_bytes() == payload and cli("verify", output)["sha256"] == sha,
              "Carved bytes failed verification")

    def repair():
        damaged = root / "damaged.png"
        damaged.write_bytes(payload[:-12])
        output = dest / "repaired.png"
        cli("repair", damaged, "--expected-sha256", sha, "--output", output)
        check(output.read_bytes() == payload and damaged.read_bytes() == payload[:-12],
              "Repair or original file differs")

    def cloning():
        capture = Path(cli("clone-image", raw, dest)["output"])
        copy = capture / "data" / "capture.dd"
        check(copy.read_bytes() == raw.read_bytes(), "Cloned bytes differ")
        cli("verify-acquisition", capture)
        copy.write_bytes(bytes(copy.stat().st_size))
        cli("verify-acquisition", capture, reject=True)

    def compare():
        later = root / "capture-after.dd"
        later.write_bytes(blank + png(b"\x30\x40\x50"))
        changes = cli("compare", raw, later)["changes"]
        check(sorted(x["observation"] for x in changes) == ["observed_after_only", "observed_before_only"],
              "Image comparison missed changed media")
        first, second = root / "earlier export", root / "later export"
        for folder in (first, second):
            folder.mkdir()
            (folder / "same.png").write_bytes(payload)
        (first / "removed.txt").write_bytes(b"gone")
        (second / "added.txt").write_bytes(b"new")
        (first / "modified.txt").write_bytes(b"old")
        (second / "modified.txt").write_bytes(b"new")
        paths = cli("compare-exports", first, second)["paths"]
        check({p: v["observation"] for p, v in paths.items()} == {
            "same.png": "same_bytes_at_path", "removed.txt": "observed_before_only",
            "added.txt": "observed_after_only", "modified.txt": "different_bytes_at_path"},
            "Incorrect export comparison")

    def tsk():
        report = Path(cli("tsk-deleted", image, dest)["output"])
        listing = (report / "data" / "tsk-deleted.txt").read_text(encoding="utf-8")
        entry = re.search(r"^r/r\s+\*\s+(\d+):\s+_ECOVER\.PNG\s*$", listing, re.MULTILINE | re.I)
        check(entry, "Sleuth Kit did not list the deleted PNG")
        capture = Path(cli("tsk-recover", image, dest, "--address", entry[1], *image_hash_args)["output"])
        check((capture / "data" / "recovered.bin").read_bytes() == payload, "Sleuth Kit recovery differed")

    def photorec():
        report = Path(cli("photorec-carve", image, dest)["output"])
        check(any(p.is_file() and p.stat().st_size == len(payload) and p.read_bytes() == payload
                  for p in (report / "data").rglob("*")), "PhotoRec did not recover the known PNG")

    cases = [("FAT32 deleted file and reused cluster", fat_recovery), ("Recovery safeguards", recovery_guards),
             ("Signature carving and SHA-256 verification", carving), ("Damaged PNG repair", repair),
             ("Image clone and tamper detection", cloning), ("Image and logical export comparison", compare)]
    if include_engines:
        cases.extend([("Sleuth Kit deleted entry extraction", tsk), ("PhotoRec carving", photorec)])
    for name, action in cases:
        try:
            action()
            results.append({"case": name, "result": "pass"})
        except Exception as exc:
            results.append({"case": name, "result": "fail", "detail": str(exc)})
    unchanged = digest(image.read_bytes()) == source_hash and digest(raw.read_bytes()) == raw_hash
    results.append({"case": "Source images preserved", "result": "pass" if unchanged else "fail"})
    return {"fixture_image_sha256": source_hash, "original_png_sha256": sha, "checks": results}



def phone_trash(exe, adb, local, expected_model):
    """Create and recover a disposable Android MediaStore item on the selected authorized USB model."""
    def run(args, data=None):
        return subprocess.run(list(map(str, args)), input=data, capture_output=True,
                              timeout=180, check=True).stdout

    phones = json.loads(run([exe, "devices", "android"]))
    matches = []
    for phone in phones:
        if phone["state"] == "device":
            model = run([adb, "-s", phone["id"], "shell", "getprop", "ro.product.model"]).strip()
            if model == expected_model.encode("ascii"):
                matches.append(phone["id"])
    check(len(matches) == 1, f"Expected one USB-authorized {expected_model}, found {len(matches)}")
    serial = matches[0]

    def shell(*args, data=None):
        raw = run([adb, "-s", serial, "shell", "-T", shlex.join(args)], data)
        out = raw.decode("utf-8", errors="replace")
        check("Exception" not in out and "Error while accessing" not in out, "Android provider error")
        return out

    tag = "OmniRecoveryQA-" + uuid.uuid4().hex
    folder = "Pictures/" + tag
    name = tag + ".png"
    uri = "content://media/external/images/media"
    item = None
    path = "/sdcard/" + folder
    original = png(bytes.fromhex(tag[-6:]))
    control_name = tag + "-unlink.png"
    control = local / control_name
    control.write_bytes(original)
    control_path = path + "/" + control_name
    shell("mkdir", path)
    try:
        run([adb, "-s", serial, "push", control, control_path])
        check(shell("sha256sum", control_path).split()[0] == digest(original),
              "Direct unlink control failed verification before deletion")
        shell("rm", control_path)
        shell("content", "insert", "--uri", uri, "--bind", "_display_name:s:" + name,
              "--bind", "mime_type:s:image/png", "--bind", "relative_path:s:" + folder + "/")
        rows = shell("content", "query", "--uri", uri, "--projection", "_id",
                     "--where", f"_display_name='{name}' AND relative_path='{folder}/'")
        ids = re.findall(r"\b_id=(\d+)\b", rows)
        check(len(ids) == 1, "Could not identify the new MediaStore fixture")
        item = uri + "/" + ids[0]
        shell("content", "write", "--uri", item, data=original)
        check(shell("sha256sum", path + "/" + name).split()[0] == digest(original),
              "Phone fixture write failed verification")
        shell("content", "update", "--uri", item, "--bind", "is_trashed:i:1")
        entries = json.loads(run([exe, "browse-android", serial, "--category", "trash"]))["entries"]
        check(not any(control_name in e["path"] for e in entries),
              "Direct unlink control appeared in the trash scan")
        found = [e for e in entries if e["path"].startswith(folder + "/") and name in e["path"]]
        check(len(found) == 1, "Trash scan missed the known item")
        output = local / "phone-export.png"
        run([exe, "export-android-file", serial, found[0]["path"], output])
        check(output.read_bytes() == original, "Exported phone item differs from original")
        return {"model": expected_model, "original_sha256": digest(original),
                "recovered_sha256": digest(output.read_bytes())}
    finally:
        try:
            if item:
                shell("content", "delete", "--uri", item)
        finally:
            # Only the generated control may remain if the push or hash check failed.
            shell("rm", "-f", control_path)
            shell("rmdir", path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("executable", type=Path)
    parser.add_argument("--engines", action="store_true", help="also require Sleuth Kit and PhotoRec")
    phone = parser.add_mutually_exclusive_group()
    phone.add_argument("--r7-adb", type=Path, metavar="ADB",
                      help="test Android trash on one USB-authorized Sharp AQUOS R7 A202SH")
    phone.add_argument("--samsung-adb", type=Path, metavar="ADB",
                        help="also test Android trash on exactly one USB-authorized Galaxy SM-A207F")
    parser.add_argument("--report", type=Path)
    args = parser.parse_args()
    exe = args.executable.resolve(strict=True)
    report = {"time_utc": datetime.now(timezone.utc).isoformat(), "system": platform.platform(),
              "version": subprocess.check_output([str(exe), "--version"], text=True).strip(),
              "binary_sha256": digest(exe.read_bytes()), "external_engines_requested": args.engines}
    with tempfile.TemporaryDirectory(prefix="OmniRecovery acceptance ") as folder:
        report.update(run_suite(exe, Path(folder), args.engines))
        adb = args.r7_adb or args.samsung_adb
        if adb:
            model, label = ("A202SH", "Sharp AQUOS R7") if args.r7_adb else ("SM-A207F", "Galaxy A20s")
            name = f"{label} MediaStore trash and verified export"
            try:
                details = phone_trash(exe, adb.resolve(strict=True), Path(folder), model)
                report["checks"].append({"case": name, "result": "pass", **details})
            except Exception as exc:
                report["checks"].append({"case": name, "result": "fail", "detail": str(exc)})
    rendered = json.dumps(report, indent=2)
    if args.report:
        args.report.write_text(rendered + "\n", encoding="utf-8")
    print(rendered)
    return int(any(item["result"] != "pass" for item in report["checks"]))


if __name__ == "__main__":
    sys.exit(main())
