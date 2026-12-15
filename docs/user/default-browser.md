# Use Helm as your default browser

On macOS, you can set the Helm desktop app as your default web browser so links from other apps and local HTML files open directly in Helm.

## Enable

Choose **Helm** in **System Settings → Desktop & Dock → Default web browser** (switch back there anytime).

## How links open

- If the active thread has its browser panel open, the link opens as a new tab there; otherwise Helm opens a new no-project thread with the browser panel maximized so you can ask an agent about the page right away.
- Pull request links for connected projects open in the PR view (when **Open pull requests in Helm** is enabled).
- [Prompt links](./prompt-links.md) to `github.com/valthvn/helm` open as a draft.
