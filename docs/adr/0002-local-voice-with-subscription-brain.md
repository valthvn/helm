# Local voice around a subscription-backed orchestrator

A call goes through three separate stages: local speech-to-text, an orchestrator running on one of the person's own AI subscriptions, then local text-to-speech. Zeron's engine already supports speech-to-speech calls on a ChatGPT subscription, but that ties the voice to one vendor. Separate stages need no API key, keep audio on the machine and leave the choice of orchestrator model open, at the cost of slower replies and of building turn-taking ourselves.
