import { T } from "gt-react";
import { cn } from "~/lib/utils";

import { CommandBlock } from "./CommandBlock";

/**
 * Setup steps for another computer: install the Helm desktop app (which provides `helm`), then
 * run `command`. Helm has no standalone installer script yet, so this points at releases.
 */
export function InstallT3Commands({
  command,
  className,
}: {
  readonly command: string;
  readonly className?: string;
}) {
  return (
    <div className={cn("space-y-2", className)}>
      <p className="text-xs text-muted-foreground">
        <T>
          Install Helm on that computer from the{" "}
          <a
            className="underline underline-offset-2 hover:text-foreground"
            href="https://github.com/valthvn/helm/releases/latest"
            target="_blank"
            rel="noreferrer noopener"
          >
            latest release
          </a>
          , then run:
        </T>
      </p>
      <CommandBlock command={command} />
      <p className="text-xs text-muted-foreground">
        <T>
          Skip the install if you already have <code className="font-mono">helm</code>. If{" "}
          <code className="font-mono">helm</code> is not found after installing, add the folder the
          installer names to your PATH.
        </T>
      </p>
    </div>
  );
}
