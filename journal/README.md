# Journal

One file per day: `journal/YYYY-MM-DD.md`. It is the project's memory of *why*: what we tried, what we found, what we decided, and what we changed our minds about. Git history says what changed; the journal says why.

**Who writes:** anyone (human or agent) doing meaningful work that day. Append your own section; never rewrite someone else's. Merge conflicts on an append-only file are trivial: keep both sides.

**When:** at the end of a working session, and immediately when something surprising is found (a spike result, a failed assumption, a measured number).

**Entry format:**

```markdown
## <short title> (<author>)

**Findings:** what we learned, with numbers and links (research notes, scorecards, commits).
**Decisions:** what was decided or proposed, and where it is recorded (ADR, ARCHITECTURE.md).
**Changed our minds:** anything we previously believed that turned out wrong, and why.
**Open questions:** what is still unknown.
**Next:** concrete next steps.
```

Keep entries short and factual. Details belong in `docs/research/`, ADRs, layer READMEs, and `experiments.jsonl`; the journal links to them.
