# Decisions

Decisions that belong to no single item: conventions, architecture choices,
things this project doesn't do. A decision about one item goes in that item's
prose instead. **Search this file and `done.md` before proposing work.**

Record a decision with `npx --no -- roadmap decide`. Entries are appended
oldest first, and each entry is **append-only**: `check --base` fails on a
changed or removed line from the first entry on. To reverse a decision, record
a new one that says so.

## 2026-09-20: Photos stay on the owner's disk

The app reads photos where they are. Rules out a hosted library.
