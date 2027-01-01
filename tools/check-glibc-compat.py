#!/usr/bin/env python3
"""Audit ELF binaries for required GLIBC and GLIBCXX symbol versions."""
from __future__ import annotations

import argparse
from dataclasses import dataclass
from pathlib import Path
import re
import shutil
import subprocess
import sys

GLIBCXX_RE = re.compile(r"\bGLIBCXX_([0-9]+(?:\.[0-9]+)*)\b")
GLIBC_RE = re.compile(r"\bGLIBC_([0-9]+(?:\.[0-9]+)*)\b")


@dataclass(frozen=True)
class BinaryGlibcReport:
    path: Path
    max_glibc: str | None
    versions: list[str]
    offending_versions: list[str]
    max_glibcxx: str | None
    ok: bool


def parse_version(raw: str) -> tuple[int, int, int]:
    parts = [int(p) for p in raw.strip().split(".")]
    while len(parts) < 3:
        parts.append(0)
    return (parts[0], parts[1], parts[2])


def extract_glibc_versions(text: str) -> list[str]:
    unique = set(GLIBC_RE.findall(text))
    return sorted(unique, key=parse_version)


def read_elf_versions_text(path: Path) -> str:
    if not path.is_file():
        raise FileNotFoundError(f"ELF binary not found: {path}")
    errors = []
    for tool, flag in (("objdump", "-p"), ("readelf", "-V")):
        binary = shutil.which(tool)
        if not binary:
            continue
        proc = subprocess.run([binary, flag, str(path)], capture_output=True, text=True, check=False)
        if proc.returncode == 0:
            return proc.stdout
        errors.append(f"{tool} {flag} failed for {path}: {(proc.stderr or proc.stdout).strip()}")
    raise RuntimeError("\n".join(errors) or "Neither objdump nor readelf is available in PATH")


def check_binary_glibc(
    path: Path, max_glibc: str = "2.31", max_glibcxx: str = "3.4.28"
) -> BinaryGlibcReport:
    limit = parse_version(max_glibc)
    cxx_limit = parse_version(max_glibcxx)
    text = read_elf_versions_text(path)
    versions = extract_glibc_versions(text)
    cxx = max(GLIBCXX_RE.findall(text), key=parse_version, default=None)
    offending = [v for v in versions if parse_version(v) > limit]
    max_found = versions[-1] if versions else None
    return BinaryGlibcReport(
        path=path,
        max_glibc=max_found,
        versions=versions,
        offending_versions=offending,
        max_glibcxx=cxx,
        ok=not offending and (cxx is None or parse_version(cxx) <= cxx_limit),
    )


def format_report(
    reports: list[BinaryGlibcReport], max_glibc: str, max_glibcxx: str = "3.4.28"
) -> str:
    lines = [f"Compatibility limits: GLIBC_{max_glibc}, GLIBCXX_{max_glibcxx}"]
    for rep in reports:
        status = "OK" if rep.ok else "FAIL"
        detail = [f"GLIBC_{rep.max_glibc}"] if rep.max_glibc else []
        if rep.max_glibcxx:
            detail.append(f"GLIBCXX_{rep.max_glibcxx}")
        if rep.offending_versions:
            detail.append("exceeds limit: " + ", ".join(f"GLIBC_{v}" for v in rep.offending_versions))
        lines.append(f"  [{status}] {rep.path}: {', '.join(detail) or 'no versioned symbols'}")
    return "\n".join(lines)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--max-glibc",
        default="2.31",
        help="Maximum allowed GLIBC symbol version (default: 2.31)",
    )
    parser.add_argument(
        "--warn-only",
        action="store_true",
        help="Report violations without failing with exit code 1",
    )
    parser.add_argument("--max-glibcxx", default="3.4.28",
                        help="Maximum GLIBCXX version (default: 3.4.28, Debian 11 libstdc++6)")
    parser.add_argument("--arch", choices=("arm64", "x64"), help="Require matching 64-bit ELF files")
    parser.add_argument("paths", nargs="+", type=Path, help="ELF files to inspect")
    args = parser.parse_args(argv)

    try:
        if args.arch:
            machine = {"arm64": 183, "x64": 62}[args.arch]
            for path in args.paths:
                with path.open("rb") as binary:
                    header = binary.read(20)
                if header[:6] != b"\x7fELF\x02\x01" or int.from_bytes(header[18:20], "little") != machine:
                    raise ValueError(f"{path} is not a {args.arch} ELF binary")
        reports = [check_binary_glibc(p, args.max_glibc, args.max_glibcxx) for p in args.paths]
    except (OSError, RuntimeError, ValueError) as exc:
        print(f"Error: {exc}", file=sys.stderr)
        return 2

    print(format_report(reports, args.max_glibc, args.max_glibcxx))
    has_failure = any(not r.ok for r in reports)
    if has_failure and not args.warn_only:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
