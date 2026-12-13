# Focused hill climbing

Owner direction, 2026-12-12. Choose one outcome with the owner and follow it through the simulation until it holds up in use. The focus sets the scope of the team. A single agent or a coordinated group can tackle it. Keep unrelated Earth systems parked. Use the L40S on RunPod, data tools, research and benchmarks as needed.

## Divide the work around one question

Start with the smallest team that can test the current hypothesis efficiently. Spend agent usage where independent work shortens the path to a decision. Give each agent a distinct question, a shared baseline, a defined deliverable and a stopping point. Use separate worktrees and serialize GPU timings. One lead integrates changes in sequence and replays the shared test after each change.

For example, if a sunlit rock face looks smooth, one agent can align photographs, another can trace the measured relief through terrain selection, and a third can check whether the ledges cast shadows. All three report against the same feature and camera path. A general cloud rewrite or a separate forest campaign waits. Revisit team size when the evidence identifies the next bottleneck.

## Choose the experience

Start with something the owner can recognize and describe precisely. Record where the illusion breaks, what already works, and what a person should be able to do while it stays convincing. Follow the evidence across the layers responsible for that experience. Keep implementation tasks scoped to their layers and use ADRs for shared changes.

Choose a small set of repeatable observations that expose different failure modes. For a visual subject these might span distance, angle and lighting. For motion they might span onset, sustained movement and recovery. For sound they might span approaching, passing behind an obstruction and emerging. Choose the observations for the problem. The transitions between them are part of the test.

## Look for omissions before tuning

The owner sets the experience. The team is responsible for finding what makes it convincing. Before proposing changes, each contributor independently reviews real examples at the requested scales. Write down what is visible and how it behaves before looking at the engine output. Include uncommon states, gaps, transitions, evidence of past events and interactions with nearby surfaces. Check multiple examples so an incidental object in one image does not become a universal rule.

Compare that inventory with the live replay. Identify what is absent, implausibly uniform, misplaced or moving incorrectly. Rank the gaps by visual impact, evidence and cost. Assign the most consequential gaps, including those the owner never mentioned. For example, in a forest look for the whole succession from seedlings to mature trees, snags, fallen trunks, fragments and decomposition. Check how those alter light, soil cover, moisture and the space where new plants grow. Verify frequency and placement against the habitat. Preserve bare patches too.

In each review, show the evidence for the choices, the largest unresolved omission, the cost at each distance and what survives a moving camera. Recheck the inventory on a held-out scene. When the owner points out a missed category, record why the comparison missed it and check related systems for the same blind spot.

## Run the loop

1. **Collect evidence first.** Index observations, source rights, conditions, uncertainty and missing coverage. Separate material suitable for measurement from examples useful for judgment. Reserve an independent case to test transfer. Keep evaluation references out of generation.
2. **Lock a baseline.** Save the revision, inputs, seed, scene, controls, hardware and replay. Capture each observation and a continuous traversal using the live engine. Record the owner's impression, one primary measure of the defect, and checks on the parts that already work.
3. **Locate the loss.** Follow the signal from measured inputs through generation, representation and presentation. Compare intermediate outputs. State one hypothesis and what result would disprove it. Prefer recovering detail already in the data before inventing more.
4. **Change one thing.** Pick the cheapest experiment that separates the competing explanations. Keep the world deterministic, the result reusable and the cost bounded by visible or active work. Subject-specific measurements belong in data. Avoid special cases keyed to a landmark, camera or reference.
5. **Replay and decide.** Compare before and after under identical conditions, then vary the conditions, reverse the traversal and check the independent case. Measure repeatability, continuity and frame cost. A still can hide a transition defect. A metric can reward the wrong effect. Show the owner where the numbers and perception disagree.
6. **Keep, revert or investigate.** Keep a change when the target improves beyond noise and the guards hold. Record failed attempts too. Follow the repo's experiment, gallery, journal and review rules. Leave one next question. Stay on the focus until the owner accepts the result or changes direction.

## Working record

Keep one short brief per focus in [goals](goals/). Link to the actual scorecards and evidence instead of duplicating them. For each round record the observation, hypothesis, change, before/after, regressions, owner feedback, verdict and next test. Give the owner the comparison and the decision in one combined report.

Use [AGENTS.md](../AGENTS.md) for worktrees, GPU locks and budgets. Run heavy jobs through [tools/remote](../tools/remote). Label L40S results separately from reference-machine gate runs. A new focus does not reset the rest of the simulation's guarantees.

First application: [Mount Olympus, from the valley to the summit](goals/olympus-four-views.md).
