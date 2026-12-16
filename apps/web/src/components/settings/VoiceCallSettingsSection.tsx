import { DEFAULT_VOICE_CALL_SETTINGS, type VoiceCallSettings } from "@t3tools/contracts";
import { useGT } from "gt-react";
import { Input } from "../ui/input";
import { Select, SelectItem, SelectPopup, SelectTrigger, SelectValue } from "../ui/select";
import { SettingsRow, SettingsSection } from "./settingsLayout";
import { useSearchableSetting } from "./settingsSearch";
import { useScopedSettings, useUpdateScopedSettings } from "./useScopedSettings";

/**
 * Global settings for bot voice calls. Rendered only inside a settings scope; the
 * OpenAI key is intentionally not duplicated here and reuses the cloud voice key.
 */
export function VoiceCallSettingsSection() {
  const gt = useGT();
  const setting = useSearchableSetting();
  const voiceCall =
    useScopedSettings((settings) => settings.voiceCall) ?? DEFAULT_VOICE_CALL_SETTINGS;
  const updateSettings = useUpdateScopedSettings();

  const save = (patch: Partial<VoiceCallSettings>) => {
    updateSettings({ voiceCall: patch });
  };

  const saveText = (field: keyof VoiceCallSettings, value: string) => {
    const next = value.trim();
    if (voiceCall[field] === next) return;
    if (field === "openaiModel") {
      save({ openaiModel: next || DEFAULT_VOICE_CALL_SETTINGS.openaiModel });
      return;
    }
    if (field === "openaiVoice") {
      save({ openaiVoice: next || DEFAULT_VOICE_CALL_SETTINGS.openaiVoice });
      return;
    }
    if (field === "localBinaryPath") {
      save({ localBinaryPath: next });
      return;
    }
    if (field === "localModelPath") {
      save({ localModelPath: next });
      return;
    }
    if (field === "language") save({ language: next });
  };

  return (
    <SettingsSection id="voice-calls" title={gt("Voice calls")}>
      <SettingsRow
        serverScoped
        settingKeys={["voiceCall"]}
        {...setting("voice-call-tts")}
        title={gt("Voice for calls")}
        description={gt(
          "How the bot speaks its replies during a call. Local uses Piper on this machine; OpenAI uses the cloud key below.",
        )}
        control={
          <Select
            value={voiceCall.ttsProvider}
            onValueChange={(value) => {
              if (value === "local" || value === "openai") save({ ttsProvider: value });
            }}
          >
            <SelectTrigger size="sm" aria-label={gt("Voice for calls")}>
              <SelectValue>
                {voiceCall.ttsProvider === "openai" ? gt("OpenAI") : gt("Local (Piper)")}
              </SelectValue>
            </SelectTrigger>
            <SelectPopup align="end" alignItemWithTrigger={false}>
              <SelectItem value="local">{gt("Local (Piper)")}</SelectItem>
              <SelectItem value="openai">{gt("OpenAI")}</SelectItem>
            </SelectPopup>
          </Select>
        }
      />
      <SettingsRow
        serverScoped
        settingKeys={["voiceCall"]}
        {...setting("voice-call-language")}
        title={gt("Recognition language")}
        description={gt(
          "Language used to understand your speech in calls. Leave empty to detect it automatically. Calls use the transcription model configured in Transcription.",
        )}
        control={
          <Input
            key={voiceCall.language}
            defaultValue={voiceCall.language}
            maxLength={16}
            placeholder={gt("Auto")}
            aria-label={gt("Recognition language")}
            className="@min-[32rem]/settings-row:w-40"
            onBlur={(event) => saveText("language", event.target.value)}
          />
        }
      />
      {voiceCall.ttsProvider === "local" ? (
        <>
          <SettingsRow
            title={gt("Install Piper manually")}
            description={gt(
              "Voice calls use Piper for local speech. Install Piper and download a voice (.onnx and .onnx.json). Place the binary at ~/.helm/userdata/speech/piper/piper and the voice in ~/.helm/userdata/speech/piper/voices, or enter paths to existing files below.",
            )}
          />
          <SettingsRow
            serverScoped
            settingKeys={["voiceCall"]}
            {...setting("voice-call-piper-binary")}
            title={gt("Piper binary path")}
            description={gt(
              "Path to the Piper executable. Leave empty to use ~/.helm/userdata/speech/piper/piper or piper on PATH.",
            )}
            control={
              <Input
                key={voiceCall.localBinaryPath}
                defaultValue={voiceCall.localBinaryPath}
                maxLength={4096}
                placeholder="~/.helm/userdata/speech/piper/piper"
                aria-label={gt("Piper binary path")}
                className="@min-[32rem]/settings-row:w-64"
                onBlur={(event) => saveText("localBinaryPath", event.target.value)}
              />
            }
          />
          <SettingsRow
            serverScoped
            settingKeys={["voiceCall"]}
            {...setting("voice-call-piper-model")}
            title={gt("Piper voice model")}
            description={gt(
              "Path to the Piper voice model (.onnx). Leave empty to use the first voice in ~/.helm/userdata/speech/piper/voices.",
            )}
            control={
              <Input
                key={voiceCall.localModelPath}
                defaultValue={voiceCall.localModelPath}
                maxLength={4096}
                placeholder="~/.helm/userdata/speech/piper/voices/voice.onnx"
                aria-label={gt("Piper voice model")}
                className="@min-[32rem]/settings-row:w-64"
                onBlur={(event) => saveText("localModelPath", event.target.value)}
              />
            }
          />
        </>
      ) : (
        <>
          <SettingsRow
            serverScoped
            settingKeys={["voiceCall"]}
            {...setting("voice-call-openai-model")}
            title={gt("OpenAI speech model")}
            description={gt("The model used to synthesize the bot's voice.")}
            control={
              <Input
                key={voiceCall.openaiModel}
                defaultValue={voiceCall.openaiModel}
                maxLength={120}
                placeholder={DEFAULT_VOICE_CALL_SETTINGS.openaiModel}
                aria-label={gt("OpenAI speech model")}
                className="@min-[32rem]/settings-row:w-56"
                onBlur={(event) => saveText("openaiModel", event.target.value)}
              />
            }
          />
          <SettingsRow
            serverScoped
            settingKeys={["voiceCall"]}
            {...setting("voice-call-openai-voice")}
            title={gt("OpenAI voice")}
            description={gt("The voice used for the bot's spoken replies.")}
            control={
              <Input
                key={voiceCall.openaiVoice}
                defaultValue={voiceCall.openaiVoice}
                maxLength={80}
                placeholder={DEFAULT_VOICE_CALL_SETTINGS.openaiVoice}
                aria-label={gt("OpenAI voice")}
                className="@min-[32rem]/settings-row:w-40"
                onBlur={(event) => saveText("openaiVoice", event.target.value)}
              />
            }
          />
          <SettingsRow
            serverScoped
            settingKeys={["cloudSpeechCredentials"]}
            {...setting("voice-call-openai-key")}
            title={gt("OpenAI API key")}
            description={gt(
              "Voice calls use the same OpenAI API key as OpenAI cloud voice. Set it from the Transcribe with control in Transcription.",
            )}
          />
        </>
      )}
    </SettingsSection>
  );
}
