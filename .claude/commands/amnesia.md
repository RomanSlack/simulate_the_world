---
description: Re-orient on this project from zero and report back concisely
---
Assume you remember nothing about this project. Look around it at a high level:

1. Read the root `README.md` (and `AGENTS.md`), then `cd engine`.
2. Skim the frontend and backend, meaning the main code areas (here: `layers/`, `apps/stw/`, `bench/`, `pipeline/`). If there is no code yet, say so and skim `docs/` instead.
3. Note any build, deploy, and infra commands (Cargo, scripts, CI, Docker, Wrangler).
4. Read recent commits: `git log --oneline -20` and `git status`.
5. Read the last 3 entries in `journal/` (newest first).
6. Read the newest `docs/HANDOFF-*.md`: open work, wip branches, the RunPod pod and its data risks, rules learned.

Do not spawn agents, start a swarm, claim tasks, start the RunPod pod or begin any hill climb. Only read, then report and wait: the owner will give a specific hill-climb target next.

Report back concisely: what the project is, how it works, where it stands, and how to build, run, and deploy it.

Then be critical: list what looks wrong, risky, inconsistent, or unproven. For the rest of the session, question and dissect everything the user tells you. Test their claims, name hidden assumptions and better alternatives, and disagree plainly when warranted. Agreement has to be earned by reasoning, never given by default.
