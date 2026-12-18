# Runpod for Simulate the World

[Official agent setup](https://agents.runpod.io/setup). On a new Codex installation, install the official plugin and approve the browser sign-in.

```sh
codex plugin marketplace add https://github.com/runpod/runpod-plugins-official.git
codex plugin add runpod@runpod
codex mcp login runpod
codex plugin list --marketplace runpod
codex mcp list
```

Expect an enabled plugin and one OAuth server at `https://mcp.runpod.io/`. The plugin already registers the server. Restart Codex Desktop to load new tools. Verify with a read of the balance and the existing pod. Keep credentials, keys and SSH addresses outside git.

## A work session

1. Check current status, price and credit for `stw-l40s-trial` (`9ipq8d8qwtt62c`). Resume the existing pod for authorized work. Wait for direct SSH readiness. A running status alone is insufficient.
2. Refresh HostName and Port for stw-pod in `/data/stw/runpod/ssh_config` from the pod's direct SSH details. Run `ssh -F /data/stw/runpod/ssh_config stw-pod /workspace/bootstrap.sh` after each restart. Check free space on both filesystems.
3. From the dedicated worktree use `tools/remote nice -n 19 env CARGO_BUILD_JOBS=4 RAYON_NUM_THREADS=4 cargo build --release -p stw-app`. The remote target is per worktree. Run GPU work under the remote GPU lock per [AGENTS.md](../AGENTS.md). Results under the worktree sync back, data outside it needs explicit sync.
4. Verify outputs locally and check for other users before stopping a pod started for the work. Confirm EXITED. Never terminate it as cleanup. Stopping clears the container build cache. The volume can be lost on termination or exhausted credit. Check backups before relying on them, especially terrain v4n. See [handoff](HANDOFF-2026-12-12.md).

## Restart findings, 2026-12-12

When direct SSH rejected the existing project key, Runpod's authenticated `exec-pod` ran `bash /workspace/bootstrap.sh`. The command can outlast the MCP call. Redirect output to a pod log and check for BOOTSTRAP_OK before retrying. The script restores the saved authorized keys, dependencies and the Vulkan configuration.

Verify that `/workspace/target` resolves to a writable directory. The persistent v4 link pointed into empty `/dev/shm/stwv4/v4` after restart. Check for readable L23.pages and index.json, not just a directory. The Olympus baseline explicitly used `STW_TERRAIN_PAGES=/workspace/stw/derived/terrain/v4n`. That alternative changes ground around Millcreek. Do not silently substitute it for v4 in unrelated comparisons.
