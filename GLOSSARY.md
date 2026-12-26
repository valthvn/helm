# Helm

An agentic development environment where one voice-driven character runs a person's coding agents for them.

## Language

### Who does the work

**Orchestrator**:
The single lead agent the person talks to, by voice or text. It starts **Tasks**, follows them and reports back, and never changes code itself.
_Avoid_: Assistant, main agent

**Nemo**:
The character that embodies the **Orchestrator** on screen and in voice: a ship's captain.
_Avoid_: Avatar, mascot, Helm (that is the app)

**Agent**:
A coding agent that carries out a **Task**, running on one of the person's own AI subscriptions.
_Avoid_: sub-agent, worker

**Bot**:
A lasting helper with a mission, one conversation, its own memory and **Routines**.
_Avoid_: Agent, assistant, automation

### The work

**Task**:
A piece of work given to one **Agent** in one project, by the **Orchestrator** or by the person.
_Avoid_: Session, chat, thread

**Routine**:
An instruction a **Bot** carries out by itself at set times.
_Avoid_: Cron, schedule, job

**Call**:
A live spoken conversation with the **Orchestrator**, open until the person ends it.
_Avoid_: Voice session, voice mode

### What an agent may do

**Access level**:
What an **Agent** may do without asking the person: Read only, Supervised, Auto-accept edits, Auto or Full access. A **Task** has exactly one. An **Agent** that can't be held to a level is never run in a wider one. A project can have one too: what its new **Tasks** start with, and the widest **Nemo** can give there.
_Avoid_: Sandbox, permission mode, auto-approve

**Approval**:
The person's answer to an **Agent** that asked before acting: once, or for the same request again in this **Task**. No **Agent** gives one; **Nemo** may only carry a plain yes or no the person said to it. The person can take back what they allowed for a **Task**. Left unanswered for 30 minutes, it is a refusal.
_Avoid_: Permission, confirmation
