# Roadmap

1. **Engine and CLI (built).** Plan, code, test, review, commit, project memory. Four stages with their own models
   and skills, a live step view and publishing to a pull request. Tested with fake CLIs only.
2. **Prove it (next).** Run about 10 real tasks. Compare quality and usage with Claude Code alone, using the usage and
   outcome saved in each run record. Stop here if it does not win.
3. **Desktop app (built, ahead of phase 2 at the owner's request).** Tauri 2 in `crates/desktop`, calling `planforge-core` directly. React UI with a project sidebar,
   plan approval, live progress and diffs. Still missing: cancel, and a real run on Windows. The screens are our own,
   styled after T3 Code.
4. **Live output.** Move OpenCode from `run` to `opencode serve` over HTTP for streaming and cancelling.
5. **SSH remotes.** Use Windows' built-in `ssh.exe`. Run each task on the server in a Docker container with only the
   worktree mounted. SSH alone is not a sandbox. Windows OpenSSH has no ControlMaster, so keep one long connection.
   It needs an OpenSSH key, not a PuTTY `.ppk`.
6. **Other platforms.** macOS and Linux.
