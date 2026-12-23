# Hard fork of Zeron

Helm starts from the source of [Zeron](https://github.com/zeronsh/zeron) (Rust engine, Luau interface, MIT) and then lives on its own, without tracking upstream. We chose this over T3 Code for the performance expected from a Rust base, and over a light fork or a Zeron template and plugin for full freedom over the interface, the voice layer and the engine.

## Consequences

- Helm owns the maintenance of more than 600,000 lines of Rust, and upstream fixes, including support for new agent versions, must be ported by hand.
- Zeron's MIT licence and copyright notice must stay in the repository.
