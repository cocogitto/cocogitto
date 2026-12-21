#!/usr/bin/env python3
"""Check the structure of the adopters table in ADOPTERS.md (format only, no network access)."""

import re
import sys

HEADER = ["Organization", "Contact", "Usage"]
ORGANIZATION_LINK = re.compile(r"^\[[^\]]+\]\(https://[^\s()]+\)$")
CONTACT_LINK = re.compile(
    r"^\[[^\]]+\]\(https://(github\.com/[A-Za-z0-9-]+|(www\.)?linkedin\.com/in/[^\s()/]+)/?\)$"
)


def split_row(line):
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def check(path):
    with open(path, encoding="utf-8") as file:
        lines = file.read().splitlines()

    errors = []
    header_index = next((i for i, line in enumerate(lines) if split_row(line) == HEADER), None)
    if header_index is None:
        return [(1, "table header must be: | " + " | ".join(HEADER) + " |")]

    names = []
    for number, line in enumerate(lines[header_index + 2 :], start=header_index + 3):
        if not line.startswith("|"):
            break
        cells = split_row(line)
        if len(cells) != len(HEADER):
            errors.append((number, f"expected {len(HEADER)} columns, found {len(cells)}"))
            continue
        organization, contacts, usage = cells
        if not ORGANIZATION_LINK.match(organization):
            errors.append((number, "Organization must be a markdown link to an https URL: [Name](https://...)"))
        for contact in contacts.split(","):
            if not CONTACT_LINK.match(contact.strip()):
                errors.append((number, "Contact must be markdown links to GitHub or LinkedIn profiles, separated by commas"))
        if not usage:
            errors.append((number, "Usage must not be empty"))
        names.append((number, organization.split("]")[0].lstrip("[").casefold()))

    if not names:
        errors.append((header_index + 1, "the table has no entries"))
    for (_, previous), (number, current) in zip(names, names[1:]):
        if current <= previous:
            errors.append((number, "entries must be in alphabetical order, without duplicates"))
    return errors


if __name__ == "__main__":
    path = sys.argv[1] if len(sys.argv) > 1 else "ADOPTERS.md"
    errors = check(path)
    for number, message in errors:
        # GitHub Actions annotation format, still readable locally
        print(f"::error file={path},line={number}::{message}")
    sys.exit(1 if errors else 0)
