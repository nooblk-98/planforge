# Roadmap

1. **Engine and CLI (built).** Plan, code, test, review, commit, project memory. Four stages with their own models
   and skills, a live step view and publishing to a pull request. Tested with fake CLIs only.
2. **Prove it (next).** Run about 10 real tasks. Compare quality and usage with Claude Code alone, using the usage and
   outcome saved in each run record. Stop here if it does not win.
3. **Desktop app.** Tauri 2 in `crates/desktop`, calling `planforge-core` directly. React UI with a project sidebar,
   plan approval, live progress from `pipeline::Event`, and a diff view. Reuse T3 Code's standalone components from
   `apps/web/src/components/ui`; its main screens depend on its own server, so write those fresh.
4. **Live output.** Move OpenCode from `run` to `opencode serve` over HTTP for streaming and cancelling.
5. **SSH remotes.** Use Windows' built-in `ssh.exe`. Run each task on the server in a Docker container with only the
   worktree mounted. SSH alone is not a sandbox. Windows OpenSSH has no ControlMaster, so keep one long connection.
   It needs an OpenSSH key, not a PuTTY `.ppk`.
6. **Other platforms.** macOS and Linux.
