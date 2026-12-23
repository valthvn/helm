# Helm

An agentic development environment where one voice-driven character runs a person's coding agents for them.

## Language

### Who does the work

**Orchestrator**:
The single lead agent the person talks to, by voice or text. It starts **Tasks**, follows them and reports back, and never changes code itself.
_Avoid_: Assistant, bot, main agent

**Nemo**:
The character that embodies the **Orchestrator** on screen and in voice: a ship's captain.
_Avoid_: Avatar, mascot, Helm (that is the app)

**Agent**:
A coding agent that carries out a **Task**, running on one of the person's own AI subscriptions.
_Avoid_: Bot, sub-agent, worker

### The work

**Task**:
A piece of work given to one **Agent** in one project, by the **Orchestrator** or by the person.
_Avoid_: Session, chat, thread

**Call**:
A live spoken conversation with the **Orchestrator**, open until the person ends it.
_Avoid_: Voice session, voice mode
