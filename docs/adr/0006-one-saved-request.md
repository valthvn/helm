# One saved request, the same for every agent

Whatever agent asks, its request takes one path through the engine (`request_input` in `crates/engine/src/sessions.rs`) and leaves one record in the Task's conversation: pending, accepted, accepted for this Task, refused, expired or cancelled, with who answered and when. An agent only ever hears yes or no. What it calls "always" or "for this session" is never used, because each agent means something else by it.

## Accepted for this Task

Only the same request again: the whole command, letter for letter, or the same files. It is read back from the Task's conversation, so it outlives a restart. A forked Task starts with none, and neither a subagent's Task nor another project ever has it. It is offered only where the agent says exactly what it wants to do. A Bot's action that sends, publishes, deletes or pays is never offered it.

The person can take it back from the Task's access menu. The request then counts as accepted once, for what already ran, and the same thing is asked again, even within the turn under way. Every request that allowed the same thing is taken back with it. No agent or plugin can do it.

## What a request says

The action, what it acts on, where it runs, and the reason when the agent gives one. The reason is the agent's own words, shown as such: nothing is decided from it. An approval also carries when it expires.

## Nobody there

An approval left alone for 30 minutes is a refusal, and the agent is told that nobody was there. What the same turn asks next waits 2 minutes, so a turn can't stay stuck for hours. An ordinary question waits as long as it takes, except from a Bot, whose next Routines would be held back: its Routine ends as "needs you" and the next ones run. A request still open when its turn or Helm stops is cancelled: what asked is gone, and answering it can't bring it back.

## The person's word through Nemo

Nemo doesn't answer, it carries. The engine reads the person's own last message to Nemo and accepts only a plain yes or no, said after the request was made, with the Task named by them or by Nemo just before. A title of one word is easily said by chance: from Nemo, it counts only next to the exact command. What Nemo writes as the answer is dropped. A request that may send, publish or delete something, or that doesn't say exactly what it does, needs a click in the Task.

## Limits we accept

- Finding out that a command publishes or deletes is a list of words. It decides only whether a spoken yes is enough, never whether to ask, and the person can still allow such a command for the Task with a click.
- Nemo's own cards and changes to MCP servers keep their own queues. They hold no agent back and already need a click.
