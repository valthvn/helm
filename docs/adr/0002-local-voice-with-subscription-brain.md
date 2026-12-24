# Local voice around a subscription-backed orchestrator

A call goes through three separate stages: local speech-to-text, an orchestrator running on one of the person's own AI subscriptions, then local text-to-speech. Zeron's engine already supports speech-to-speech calls on a ChatGPT subscription, but that ties the voice to one vendor. Separate stages need no API key, keep audio on the machine and leave the choice of orchestrator model open, at the cost of slower replies and of building turn-taking ourselves.

## Amended on 24 December 2026: voice services, by choice

The two local stages can each be handed to a voice service, separately, with the person's own key: Gemini, xAI and ElevenLabs listen and speak, OpenAI only listens (its speech endpoint shuts down on 6 January 2027). Local voices sound poorer than the services' and weigh on small computers, and some people already pay for one of them. The orchestrator stays on a subscription.

Local remains the default, and nothing is sent until a key is given and a service chosen. The settings say what leaves the computer: the recordings for a service that listens, the text of Nemo's answers for one that speaks. A service that fails is left for two minutes and the local model takes its place when it is installed, which Nemo says once. Only whole turns and the stretches between pauses are sent, never the running pieces a local model gets, since each request is paid for.
