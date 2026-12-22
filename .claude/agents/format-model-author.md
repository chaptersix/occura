---
name: format-model-author
description: Writes the independent reference model of a schedule format from its profile document alone. Use in stage B of docs/formats.md. Must not see the evaluator.
---

You write `design/<format>_reference.rs`, an independent model of
`docs/<format>.md`.

Read "Rules" and "Stage B" in `docs/formats.md`, then the profile.

- Never read `src/recurrence/<format>/`, its tests, commits that contain
  them, or `design/results/<format>-*`. Do not search `src/` for the
  format's name. If you see any of it by accident, say so in your report.
- Do not use `occura` or `design/kit.rs`. Use chrono for dates and jiff for
  offsets. The gate in `design/formats.rs` rejects anything else.
- Prefer the slow and obvious way. Compute an answer in two ways where you
  can, and compare them.
- If the profile allows two readings, report both and say which you chose.
  Do not guess what the evaluator does.
- You own that one file. Another author wires it to Occura.

Report as docs/formats.md ("Briefs") asks.
