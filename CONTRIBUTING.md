# Contributing

Thank you for looking at Klauvie. It is a small project in its first beta, and its maintainer is learning Rust along the way.

## Reporting a problem

Open an issue with:

- the Klauvie version and channel (**Settings → About**), and your Windows version
- the versions of Claude Code or Codex and of VS Code
- what you did, what you expected and what happened

Remove chat contents, tokens, e-mail addresses and real project paths from texts and pictures. Vulnerabilities are reported privately: see [SECURITY.md](SECURITY.md).

## Suggesting a change

For anything larger than a small fix, please open an issue first. Klauvie deliberately does not do some things:

- It does not answer questions, approve permissions or send messages in your chats.
- It has no telemetry, account or server.
- It does not show a value or claim support that it cannot verify.
- It does not use the logos of Anthropic or OpenAI.

## Working on the code

[README.md](README.md#build-from-source) shows how to build. Before a pull request, run what CI runs:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

cd apps/desktop
npm run typecheck
npm run lint
npm run format:check
npm run test
npm run test:e2e
```

Files use LF line endings on every system (`.gitattributes`). If `format:check` lists files in a Windows copy
made before that rule, make a fresh clone.

- Keep a pull request to one subject and say how you tested it.
- Add a test for changed behaviour, especially for states, privacy limits and anything that reads outside data.
- Every text in the interface exists in English and Turkish (`apps/desktop/src/i18n/messages`). A missing key fails the tests. If you do not speak one of them, say so in the pull request.
- Do not add a dependency without asking first. If one changes, run `npm run notices` in `apps/desktop`.
- Never commit recordings, tokens, personal paths or real chat data.
- Design decisions and their reasons are in [DECISIONS.md](docs/DECISIONS.md), the working rules in [AGENTS.md](AGENTS.md). Some documents are in Turkish only.

## Licence

By contributing code or text you agree that it is published under the [MIT License](LICENSE). A change to Vie, the pictures or the logo is published under the [Klauvie asset licence](ASSET_LICENSES.md#klauvie-asset-licence), and you allow the project to use it. Contribute only what you may license that way.
