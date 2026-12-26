# One access level for every agent

What an agent may do without asking was three settings that didn't agree: `access`, `sandbox` and `auto_approve`. Only the first decided anything; the second was shown, capped and stored, but an agent set to a read-only sandbox with full access ran with full access. There is now one level, the same word everywhere, from the strictest to the widest: Read only, Supervised, Auto-accept edits, Auto, Full access. A Task, a run and a Bot carry that level and nothing else.

`crates/harness/src/access.rs` holds one table, agent by level: the agent's own setting that Helm uses, or why the agent has no such level. The engine, Helm's tools and the interface read it. An agent asked for a level it lacks runs in its nearest stricter one, or doesn't run and says why. It never runs in a wider one.

Read only is made of what the agent can't do, not of an instruction: the tools that change things are taken away or its own sandbox holds them, the person's MCP servers and Helm's own tools are left out, and whatever still asks is refused without bothering anyone. An agent that Helm can't hold that way doesn't offer it.

## A project's own level

The person can give a project a level. Their new Tasks there start with it, and they can still choose another for one Task. For Nemo, and for a Task of another project, it is the widest a new Task can have: the engine caps what they ask, so it doesn't depend on what an agent was told. A Task's own children in its own project follow the Task, whose level the person chose. Agents can't change a project's level.

The level belongs to one copy of the project. Its name and picture are shared between a repository's copies, but a level given on one device says nothing of another. A project with no level leaves things as they were: the person's last pick for them, Full access for Nemo.

## What we kept

- **Older builds.** They require a `sandbox` in what they receive, so it is still written, derived from the level. It is never read, and neither is `autoApprove`: an old value can't widen a level.
- **Codex's `untrusted` policy.** Its documentation calls the policy retired, and Codex 0.180 refuses it in a configuration file but still takes it with a thread. The documented replacement, marking the project untrusted, gives way to an `approval_policy` in the person's own settings, so a person who chose `never` would no longer be asked. Helm keeps the request and reads the answer: a thread that would ask less or write more than the level allows doesn't start.
- **Claude Code's full access** still asks, and Helm answers yes. The level can then change without a new process.
