+++
id = "thumbnail-cache"
title = "Cache a thumbnail of every photo"
filed = 2026-08-03
milestone = ["public-beta"]
depends_on = ["read-exif"]
closed = 2026-10-10
outcome = "shipped"
reason = "changed"
shipped_as = "#4"
+++

Drawing full-size photos was too slow. Thumbnails take their rotation from
[the EXIF data](read-exif.md), and the [timeline](../items/timeline.md) draws
them. They stay [on the owner's disk](../decisions.md), in the
[freedesktop layout](https://specifications.freedesktop.org/thumbnail-spec/latest/).

**2026-10-02, from the review:** Portrait photos came out sideways: a
camera’s “Orientation” tag was ignored.

**2026-10-10:** Shipped as #4, changed from the plan: one size, 256 × 256, not
three.
