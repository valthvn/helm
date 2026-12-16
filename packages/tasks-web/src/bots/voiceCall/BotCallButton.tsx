import { scopeThreadRef, scopedThreadKey } from "@t3tools/client-runtime/environment";
import { BOTS_RPC_METHODS } from "@t3tools/tasks-contracts/v1";
import { useGT } from "gt-react";
import { PhoneCallIcon } from "lucide-react";

import { Button } from "../../../../../apps/web/src/components/ui/button.tsx";
import {
  Tooltip,
  TooltipPopup,
  TooltipTrigger,
} from "../../../../../apps/web/src/components/ui/tooltip.tsx";
import { useExperimentalFeatureRpcPermission } from "../../../../../apps/web/src/extensionApi.ts";
import type { ExperimentalWebComposerAccessoryProps } from "../../../../../apps/web/src/product/WebFeature.ts";
import { useBots } from "../botData.tsx";
import { setVoiceCallOpen, useVoiceCallOpen } from "./voiceCallStore.ts";

/** The bot chat's call toggle beside the composer's dictation button. Nothing for other chats. */
export function BotCallButton({ environmentId, threadId }: ExperimentalWebComposerAccessoryProps) {
  const gt = useGT();
  const { bots, loaded, enabled } = useBots(environmentId);
  const bot =
    enabled && loaded && threadId !== null
      ? bots.find((item) => item.threadId === threadId)
      : undefined;
  const canCall = useExperimentalFeatureRpcPermission(environmentId, BOTS_RPC_METHODS.callTurn);
  const threadKey =
    bot !== undefined && threadId !== null
      ? scopedThreadKey(scopeThreadRef(environmentId, threadId))
      : null;
  const open = useVoiceCallOpen(threadKey);
  if (bot === undefined || threadKey === null || !canCall) return null;
  const label = gt("Call {name}", { name: bot.agent.name });
  return (
    <Tooltip>
      <TooltipTrigger
        render={
          <Button
            type="button"
            variant="ghost"
            size="icon-sm"
            className="shrink-0"
            aria-label={label}
            aria-pressed={open}
            onPointerDown={(event) => event.preventDefault()}
            onClick={() => setVoiceCallOpen(threadKey, !open)}
          />
        }
      >
        <PhoneCallIcon aria-hidden="true" />
      </TooltipTrigger>
      <TooltipPopup side="top">{label}</TooltipPopup>
    </Tooltip>
  );
}
