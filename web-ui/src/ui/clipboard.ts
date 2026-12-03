/**
 * CSP-safe clipboard copy helper with button feedback and graceful non-throwing fallback.
 */
export async function copyTextWithFeedback(
  text: string,
  button: HTMLButtonElement,
  onFallback?: (message: string) => void,
): Promise<void> {
  const originalLabel = button.dataset.origLabel ?? button.textContent ?? "Copy";
  button.dataset.origLabel = originalLabel;

  try {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      await navigator.clipboard.writeText(text);
      button.textContent = "Copied ✓";
      window.setTimeout(() => {
        button.textContent = originalLabel;
      }, 1500);
      return;
    }
  } catch {
    // Fall through to graceful notice below.
  }

  onFallback?.("Clipboard API unavailable in this browser context — please select and copy the command manually.");
}
