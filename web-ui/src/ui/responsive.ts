export const COMPACT_VIEWPORT_MAX_PX = 980;
export const MOBILE_VIEWPORT_MAX_PX = 640;
export const COMPACT_CANVAS_MAX_PX = 420;
export const MAX_CANVAS_WRAP_LINES = 4;
export const MIN_CANVAS_CHARS_PER_LINE = 18;
export const MAX_CANVAS_TEXT_CHARS = 512;

export interface ChartLayoutMetrics {
  readonly compact: boolean;
  readonly padL: number;
  readonly padR: number;
  readonly fontSizePx: number;
  readonly stackedLegend: boolean;
  readonly maxPromptChars: number;
}

function clampInt(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) {
    return min;
  }
  return Math.max(min, Math.min(max, Math.floor(value)));
}

/**
 * Classifies whether the current viewport uses the compact mobile/tablet shell (`<= 980px`).
 * Non-finite or non-positive widths fail safely to desktop (`false`) for headless/test stability.
 */
export function isCompactViewport(viewportWidthPx: number): boolean {
  return Number.isFinite(viewportWidthPx) && viewportWidthPx > 0 && viewportWidthPx <= COMPACT_VIEWPORT_MAX_PX;
}

/**
 * Defaults the bottom Live Trace Drawer collapsed on compact viewports (`<= 980px`)
 * and expanded on desktop (`> 980px`).
 */
export function initialTraceDrawerOpenForViewport(viewportWidthPx: number): boolean {
  return !isCompactViewport(viewportWidthPx);
}

/**
 * Computes crisp padding, typography, legend stacking, and prompt line budget for a canvas width.
 */
export function computeChartMetrics(canvasWidthPx: number): ChartLayoutMetrics {
  const safeWidth =
    Number.isFinite(canvasWidthPx) && canvasWidthPx > 0 ? canvasWidthPx : COMPACT_CANVAS_MAX_PX;

  if (safeWidth < COMPACT_CANVAS_MAX_PX) {
    return {
      compact: true,
      padL: 50,
      padR: 10,
      fontSizePx: 10,
      stackedLegend: true,
      maxPromptChars: clampInt((safeWidth - 28) / 6.5, MIN_CANVAS_CHARS_PER_LINE, 48),
    };
  }

  return {
    compact: false,
    padL: 64,
    padR: 16,
    fontSizePx: 11,
    stackedLegend: false,
    maxPromptChars: clampInt((safeWidth - 40) / 7.2, 36, 96),
  };
}

/**
 * Deterministically wraps canvas prompt text into at most `maxLines` lines so centered
 * empty-state instructions never clip past narrow mobile canvas edges.
 */
export function wrapCanvasText(
  text: string,
  maxCharsPerLine: number,
  maxLines = MAX_CANVAS_WRAP_LINES,
): readonly string[] {
  const trimmed = text.slice(0, MAX_CANVAS_TEXT_CHARS).trim();
  if (trimmed.length === 0) {
    return [];
  }

  const lineCap = clampInt(maxCharsPerLine, MIN_CANVAS_CHARS_PER_LINE, MAX_CANVAS_TEXT_CHARS);
  const maxAllowedLines = clampInt(maxLines, 1, MAX_CANVAS_WRAP_LINES);
  const words = trimmed.split(/\s+/);

  const lines: string[] = [];
  let current = "";

  const pushLine = (line: string): boolean => {
    lines.push(line);
    return lines.length >= maxAllowedLines;
  };

  for (const rawWord of words) {
    if (lines.length >= maxAllowedLines) {
      break;
    }

    let word = rawWord;
    if (word.length > lineCap) {
      if (current.length > 0) {
        if (pushLine(current)) {
          current = "";
          break;
        }
        current = "";
      }
      while (word.length > lineCap && lines.length < maxAllowedLines) {
        if (pushLine(word.slice(0, lineCap))) {
          word = "";
          break;
        }
        word = word.slice(lineCap);
      }
      if (word.length > 0 && lines.length < maxAllowedLines) {
        current = word;
      }
      continue;
    }

    if (current.length === 0) {
      current = word;
    } else if (current.length + 1 + word.length <= lineCap) {
      current = `${current} ${word}`;
    } else {
      if (pushLine(current)) {
        current = "";
        break;
      }
      current = word;
    }
  }

  if (current.length > 0 && lines.length < maxAllowedLines) {
    lines.push(current);
  }

  return lines;
}
