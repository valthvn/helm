# Voice calls

Talk to a bot by voice from its chat and hear its replies. A call is turn by turn: you speak, Helm sends the transcript to the bot, and the bot's written answer is spoken back before the next turn.

## Set up speech

Voice calls use the speech recognition model configured in **Settings → Voice → Transcription**. Download and select a model there before calling. In **Settings → Voice → Voice calls**:

- **Voice for calls**: choose **Local (Piper)** or **OpenAI**.
- **Recognition language**: leave empty to detect the language automatically, or enter a code such as `fr` or `en`. This applies to call recognition only.
- **Local (Piper)**: Helm does not download Piper or its voices. Install Piper yourself, then place the executable at `~/.helm/userdata/speech/piper/piper` (`piper.exe` on Windows) and a voice model with its config at `~/.helm/userdata/speech/piper/voices/<name>.onnx` and `~/.helm/userdata/speech/piper/voices/<name>.onnx.json`. You can also enter explicit **Piper binary path** and **Piper voice model** paths. Leaving the paths empty also checks for `piper` on `PATH` and the first voice in the default voices folder. Piper runs on the machine that runs the bot.
- **OpenAI**: reuses the OpenAI API key configured for OpenAI cloud voice in **Settings → Voice**. Choose **OpenAI speech model** and **OpenAI voice** in **Voice calls**. Reply text is sent to OpenAI for synthesis.

Voice call settings are saved on the environment, so each connected computer has its own setup.

## Make a call

Open a bot's chat and click **Call** in the top right. Allow microphone access. The call shows **Listening…** while recording. Speak and pause when you finish to send automatically, or click **End turn**. The bot's reply appears and is spoken. You can stop playback, and after a reply or an error click **Speak again** to continue. Click **Hang up** to end the call.

Each spoken turn and the bot's answer are written to the bot's permanent chat as normal messages, so the conversation continues there after the call. If the bot fails or takes too long, your message stays in its chat. A bot that is busy with another turn cannot take a call until that turn ends.

## Requirements and limits

- Turn by turn, not full duplex: the microphone listens between turns, and you can stop a reply while it plays.
- Up to 60 seconds per spoken turn.
- Local speech recognition models, Piper and Piper voices are not downloaded automatically. Select a transcription model in **Settings → Voice → Transcription** and install the Piper binary and voice files manually.
- Browser recording needs HTTPS or localhost. Use the desktop app or a secure connection for a remote server; plain HTTP does not expose the microphone.
- Voice calls work in the desktop and web clients. The mobile app is not shipped yet.
