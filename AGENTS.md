# SAN AI development

- Keep changes focused on one reviewable milestone. Use a feature branch and PR. Leave merges to the maintainer.
- Keep native operations in Rust. Expose narrow typed Tauri commands to the main window. Treat all model output and tool results as untrusted data. Never invoke a shell, remote endpoint or tool based on free-form output.
- Keep credentials, local state, screenshots containing personal data, logs, models and database files out of Git. Do not hardcode a user's name, desktop paths, inbox, system readings or model speed.
- Preserve the approved Command Centre layout, local assets, keyboard operation, reduced motion and fixed chat clearance. Label capabilities that are not live. Keep the interface usable with Ollama stopped.
- Set conservative defaults for a 16 GB Windows laptop. Avoid continuous polling and background inference. Keep new heavyweight runtimes optional.
- Run cargo fmt --all -- --check, cargo test --locked -p san-core, npm run build and npm test. For native changes, also build on Windows and check docs/architecture.md. Document anything untested and distinguish mock checks from hardware results.
