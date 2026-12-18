import type { WalAppendRequest } from "../generated/protocol/WalAppendRequest";
import type { WalFaultKind } from "../generated/protocol/WalFaultKind";
import type { WalFaultSimRequest } from "../generated/protocol/WalFaultSimRequest";
import type { WalFaultSimulation } from "../generated/protocol/WalFaultSimulation";
import type { WalFrameDetail } from "../generated/protocol/WalFrameDetail";
import type { WalLookupRequest } from "../generated/protocol/WalLookupRequest";
import { formatBytes, formatCount, formatLatencyUs } from "../charts/scale";
import { validateWalAppendRequest, validateWalLookupRequest } from "../protocol/codec";
import { WAL_FRAME_HEADER_BYTES, WAL_MAX_KEY_BYTES, WAL_MAX_VALUE_BYTES } from "../protocol/constants";
import type { MissionControlState } from "../state/store";

export type HexRegion = "crc" | "ts" | "klen" | "vlen" | "key" | "val" | "corrupt";

export interface HexByteCell {
  readonly relOffset: number;
  readonly hex: string;
  readonly ascii: string;
  readonly region: HexRegion;
}

export interface HexRow {
  readonly rowOffset: number;
  readonly cells: readonly HexByteCell[];
}

export interface WalViewActions {
  readonly append: (req: WalAppendRequest) => void;
  readonly lookup: (req: WalLookupRequest) => void;
  readonly inspectFrame: (seq: number) => void;
  readonly simulateFault: (req: WalFaultSimRequest) => void;
}

function requireEl<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id);
  if (!el) {
    throw new Error(`Missing required Binary WAL DOM element: #${id}`);
  }
  return el as T;
}

export function formatHexU32(val: number): string {
  return `0x${(val >>> 0).toString(16).padStart(8, "0")}`;
}

export function formatFprX10000(fprX10000: number): string {
  return `${(fprX10000 / 100).toFixed(2)}%`;
}

/**
 * Extracts bounded `key_len` (`u16` LE at 12..14) and `val_len` (`u32` LE at 14..18) directly
 * from a damaged/truncated WAL frame hex string so Key and Value bytes stay accurately colored.
 */
export function parseDamagedFrameLengths(frameHex: string): {
  readonly keyLen: number;
  readonly valLen: number;
} {
  const byteCount = Math.floor(frameHex.length / 2);
  if (byteCount < WAL_FRAME_HEADER_BYTES) {
    return { keyLen: 0, valLen: 0 };
  }
  const byteAt = (idx: number): number =>
    Number.parseInt(frameHex.slice(idx * 2, idx * 2 + 2), 16) || 0;
  const rawKeyLen = byteAt(12) | (byteAt(13) << 8);
  const rawValLen =
    (byteAt(14) | (byteAt(15) << 8) | (byteAt(16) << 16) | (byteAt(17) << 24)) >>> 0;
  const remaining = Math.max(0, byteCount - WAL_FRAME_HEADER_BYTES);
  const keyLen = Math.min(rawKeyLen, WAL_MAX_KEY_BYTES, remaining);
  const valLen = Math.min(rawValLen, WAL_MAX_VALUE_BYTES, Math.max(0, remaining - keyLen));
  return { keyLen, valLen };
}

/**
 * Pure byte-offset classifier splitting a raw WAL frame hex dump into 16-byte rows with
 * exact framing region tags (`crc`, `ts`, `klen`, `vlen`, `key`, `val`, `corrupt`).
 */
export function buildHexRows(
  frameHex: string,
  baseOffset: number,
  keyOffset: number,
  keyLen: number,
  valueOffset: number,
  valueLen: number,
  damagedRelOffset: number | null = null,
): HexRow[] {
  const byteCount = Math.floor(frameHex.length / 2);
  const rows: HexRow[] = [];
  const keyEnd = keyOffset + keyLen;
  const valEnd = valueOffset + valueLen;

  for (let rowStart = 0; rowStart < byteCount; rowStart += 16) {
    const cells: HexByteCell[] = [];
    const rowEnd = Math.min(rowStart + 16, byteCount);
    for (let rel = rowStart; rel < rowEnd; rel += 1) {
      const pair = frameHex.slice(rel * 2, rel * 2 + 2).toLowerCase();
      const byteVal = Number.parseInt(pair, 16);
      const ascii = byteVal >= 0x20 && byteVal <= 0x7e ? String.fromCharCode(byteVal) : ".";

      let region: HexRegion;
      if (damagedRelOffset !== null && rel === damagedRelOffset) {
        region = "corrupt";
      } else if (rel < 4) {
        region = "crc";
      } else if (rel < 12) {
        region = "ts";
      } else if (rel < 14) {
        region = "klen";
      } else if (rel < 18) {
        region = "vlen";
      } else if (rel >= keyOffset && rel < keyEnd) {
        region = "key";
      } else if (rel >= valueOffset && rel < valEnd) {
        region = "val";
      } else {
        region = "val";
      }

      cells.push({ relOffset: rel, hex: pair, ascii, region });
    }
    rows.push({ rowOffset: baseOffset + rowStart, cells });
  }
  return rows;
}

/**
 * Isolated DOM controller for Module 03 (`03 Binary WAL`) on `/lab`.
 */
export class BinaryWalView {
  private readonly actions: WalViewActions;

  // Metrics strip
  private readonly sourceBadge = requireEl<HTMLElement>("wal-source-badge");
  private readonly statSegment = requireEl<HTMLElement>("wal-stat-segment");
  private readonly statRing = requireEl<HTMLElement>("wal-stat-ring");
  private readonly statKeys = requireEl<HTMLElement>("wal-stat-keys");
  private readonly statBloom = requireEl<HTMLElement>("wal-stat-bloom");
  private readonly statWriteUs = requireEl<HTMLElement>("wal-stat-write-us");
  private readonly statFsyncUs = requireEl<HTMLElement>("wal-stat-fsync-us");

  // Append form
  private readonly appendForm = requireEl<HTMLFormElement>("wal-append-form");
  private readonly inputKey = requireEl<HTMLInputElement>("wal-input-key");
  private readonly inputValue = requireEl<HTMLInputElement>("wal-input-value");
  private readonly appendError = requireEl<HTMLElement>("wal-append-error");
  private readonly appendReceipt = requireEl<HTMLElement>("wal-append-receipt");
  private readonly btnAppend = requireEl<HTMLButtonElement>("btn-wal-append");

  // Lookup form
  private readonly lookupForm = requireEl<HTMLFormElement>("wal-lookup-form");
  private readonly lookupInput = requireEl<HTMLInputElement>("wal-lookup-key");
  private readonly lookupError = requireEl<HTMLElement>("wal-lookup-error");
  private readonly lookupResultBox = requireEl<HTMLElement>("wal-lookup-result");
  private readonly btnLookup = requireEl<HTMLButtonElement>("btn-wal-lookup");

  // Fault simulator
  private readonly faultForm = requireEl<HTMLFormElement>("wal-fault-form");
  private readonly faultSelect = requireEl<HTMLSelectElement>("wal-fault-kind");
  private readonly faultSeqInput = requireEl<HTMLInputElement>("wal-fault-seq");
  private readonly faultResultBox = requireEl<HTMLElement>("wal-fault-result");
  private readonly faultStepsBody = requireEl<HTMLTableSectionElement>("wal-fault-steps-body");
  private readonly btnRunFault = requireEl<HTMLButtonElement>("btn-wal-run-fault");

  // Recent frames & Hex Inspector
  private readonly framesBody = requireEl<HTMLTableSectionElement>("wal-frames-body");
  private readonly hexTitle = requireEl<HTMLElement>("wal-hex-title");
  private readonly hexMeta = requireEl<HTMLElement>("wal-hex-meta");
  private readonly hexBody = requireEl<HTMLElement>("wal-hex-body");

  private lastFramesKey = "";
  private lastHexKey = "";
  private lastFaultKey = "";
  private lastLookupKey = "";

  constructor(actions: WalViewActions) {
    this.actions = actions;
    this.bindEvents();
  }

  private bindEvents(): void {
    this.appendForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const checked = validateWalAppendRequest({
        key: this.inputKey.value,
        value: this.inputValue.value,
      });
      if (!checked.ok) {
        this.appendError.textContent = checked.error.detail;
        this.appendError.hidden = false;
        return;
      }
      this.appendError.hidden = true;
      this.actions.append(checked.value);
    });

    const appendPresets = document.querySelectorAll<HTMLButtonElement>("[data-wal-preset]");
    for (const btn of appendPresets) {
      btn.addEventListener("click", () => {
        const key = btn.dataset.walKey ?? "guest:entry";
        const val = btn.dataset.walVal ?? "Sequential append synced with IEEE CRC32";
        this.inputKey.value = key;
        this.inputValue.value = val;
        this.appendError.hidden = true;
      });
    }

    this.lookupForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const checked = validateWalLookupRequest({ key: this.lookupInput.value });
      if (!checked.ok) {
        this.lookupError.textContent = checked.error.detail;
        this.lookupError.hidden = false;
        return;
      }
      this.lookupError.hidden = true;
      this.actions.lookup(checked.value);
    });

    const quickLookups = document.querySelectorAll<HTMLButtonElement>("[data-wal-lookup]");
    for (const btn of quickLookups) {
      btn.addEventListener("click", () => {
        const key = btn.dataset.walLookup ?? "missing:probe";
        this.lookupInput.value = key;
        this.lookupError.hidden = true;
        const checked = validateWalLookupRequest({ key });
        if (checked.ok) {
          this.actions.lookup(checked.value);
        }
      });
    }

    this.faultForm.addEventListener("submit", (ev) => {
      ev.preventDefault();
      const fault = this.faultSelect.value as WalFaultKind;
      const rawSeq = this.faultSeqInput.value.trim();
      let targetSeq: number | null = null;
      if (rawSeq.length > 0) {
        const parsed = Number(rawSeq);
        if (!Number.isSafeInteger(parsed) || parsed < 1) {
          return;
        }
        targetSeq = parsed;
      }
      this.actions.simulateFault({ fault, target_seq: targetSeq });
    });
  }

  public render(state: MissionControlState): void {
    const connected = state.connection.status === "connected";
    this.btnAppend.disabled = !connected;
    this.btnLookup.disabled = !connected;
    this.btnRunFault.disabled = !connected;

    const snap = state.walSnapshot;
    this.sourceBadge.textContent = state.walIsBaseline ? "BASELINE SEED" : "LIVE DISK WAL";
    this.sourceBadge.className = state.walIsBaseline
      ? "term-badge term-warn mono"
      : "term-badge term-ok mono";

    this.statSegment.textContent = `seg #${snap.active_segment_id} · ${formatBytes(snap.active_segment_bytes)} / ${formatBytes(snap.segment_max_bytes)}`;
    this.statRing.textContent = `${snap.segment_count} / ${snap.max_segments} segs (${formatBytes(snap.total_disk_bytes)})`;
    this.statKeys.textContent = `${formatCount(snap.live_keys)} keys · ${formatCount(snap.total_frames)} frames`;
    this.statBloom.textContent = `${snap.bloom_set_bits}/${snap.bloom_bits} bits (${formatFprX10000(snap.bloom_fpr_x10000)} FPR)`;
    this.statWriteUs.textContent = formatLatencyUs(snap.last_write_us);
    this.statFsyncUs.textContent = formatLatencyUs(snap.last_fsync_us);

    if (state.walLastAppend) {
      const a = state.walLastAppend;
      this.appendReceipt.hidden = false;
      this.appendReceipt.textContent = `Committed seq #${a.frame.summary.seq} @ seg #${a.frame.summary.segment_id} +0x${a.frame.summary.offset.toString(16)} · ${a.frame.summary.frame_len} B · CRC ${formatHexU32(a.frame.summary.crc32)} · write ${formatLatencyUs(a.write_us)} · fsync ${formatLatencyUs(a.fsync_us)}`;
    } else {
      this.appendReceipt.hidden = true;
    }

    this.renderLookup(state);
    this.renderFramesTable(state);
    this.renderFaultSim(state.walLastFault);
    this.renderHexInspector(state.walInspectedFrame, state.walLastFault);
  }

  private renderLookup(state: MissionControlState): void {
    const res = state.walLastLookup;
    const key = res ? `${res.key}:${res.status}:${res.elapsed_us}:${res.frame?.summary.seq ?? 0}` : "none";
    if (key === this.lastLookupKey) {
      return;
    }
    this.lastLookupKey = key;

    this.lookupResultBox.replaceChildren();
    if (!res) {
      const hint = document.createElement("div");
      hint.className = "wal-empty mono";
      hint.textContent = "Run a lookup to probe the 5-hash Bloom filter before touching disk.";
      this.lookupResultBox.appendChild(hint);
      return;
    }

    const head = document.createElement("div");
    head.className = "wal-lookup-head";
    const badge = document.createElement("span");
    if (res.status === "bloom_rejected") {
      badge.className = "term-badge term-ok mono";
      badge.textContent = "BLOOM REJECTED · 0 DISK READS";
    } else if (res.status === "disk_hit") {
      badge.className = "term-badge term-ok mono";
      badge.textContent = "DISK HIT · CRC32 VERIFIED";
    } else {
      badge.className = "term-badge term-warn mono";
      badge.textContent = "BLOOM FALSE POSITIVE · 0 DISK READS";
    }
    const timing = document.createElement("span");
    timing.className = "mono wal-lookup-meta";
    timing.textContent = `total ${formatLatencyUs(res.elapsed_us)} · disk ${formatLatencyUs(res.disk_read_us)} · reads ${res.disk_reads}`;
    head.append(badge, timing);
    this.lookupResultBox.appendChild(head);

    const probes = document.createElement("div");
    probes.className = "mono wal-probe-row";
    probes.textContent = `Bloom bits probed [${res.bloom_probe_indices.join(", ")}]`;
    this.lookupResultBox.appendChild(probes);

    if (res.frame) {
      const val = document.createElement("div");
      val.className = "mono wal-lookup-val";
      val.textContent = `seq #${res.frame.summary.seq} @ seg #${res.frame.summary.segment_id} +0x${res.frame.summary.offset.toString(16)} -> "${res.frame.summary.value}"`;
      this.lookupResultBox.appendChild(val);
    }
  }

  private renderFramesTable(state: MissionControlState): void {
    const frames = state.walSnapshot.recent_frames;
    const selectedSeq = state.walInspectedFrame.summary.seq;
    const connected = state.connection.status === "connected";
    const activeSeg = state.walSnapshot.active_segment_id;
    const key = `${connected ? 1 : 0}:${activeSeg}:${selectedSeq}:${frames.map((f) => `${f.seq}@${f.offset}`).join("|")}`;
    if (key === this.lastFramesKey) {
      return;
    }
    this.lastFramesKey = key;

    this.framesBody.replaceChildren();
    if (frames.length === 0) {
      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 6;
      td.className = "table-empty";
      td.textContent = "No WAL frames recorded yet.";
      tr.appendChild(td);
      this.framesBody.appendChild(tr);
      return;
    }

    for (const f of frames) {
      const tr = document.createElement("tr");
      if (f.seq === selectedSeq) {
        tr.className = "wal-row-active";
      }

      const cells = [
        `#${f.seq}`,
        `seg ${f.segment_id} +0x${f.offset.toString(16)}`,
        `${f.frame_len} B`,
        formatHexU32(f.crc32),
        f.key,
      ];
      for (const text of cells) {
        const td = document.createElement("td");
        td.className = "mono";
        td.textContent = text;
        tr.appendChild(td);
      }

      const tdAct = document.createElement("td");
      tdAct.className = "wal-row-actions";
      const btnHex = document.createElement("button");
      btnHex.type = "button";
      btnHex.className = "btn btn-ghost btn-xs";
      btnHex.textContent = "Hex";
      btnHex.disabled = !connected;
      btnHex.addEventListener("click", () => this.actions.inspectFrame(f.seq));

      const btnCorrupt = document.createElement("button");
      btnCorrupt.type = "button";
      btnCorrupt.className = "btn btn-ghost btn-xs";
      btnCorrupt.textContent = "Bit-Flip";
      const inActiveSeg = f.segment_id === activeSeg;
      btnCorrupt.disabled = !connected || !inActiveSeg;
      if (!inActiveSeg) {
        btnCorrupt.title = "Rotated segment (only active segment frames support Bit-Flip)";
      }
      btnCorrupt.addEventListener("click", () => {
        this.faultSeqInput.value = String(f.seq);
        this.faultSelect.value = "bit_flip_payload";
        this.actions.simulateFault({ fault: "bit_flip_payload", target_seq: f.seq });
      });

      tdAct.append(btnHex, btnCorrupt);
      tr.appendChild(tdAct);
      this.framesBody.appendChild(tr);
    }
  }

  private renderFaultSim(sim: WalFaultSimulation | null): void {
    const key = sim
      ? `${sim.fault}:${sim.target_seq}:${sim.mutated_offset}:${sim.truncated_bytes}:${sim.replay_us}`
      : "none";
    if (key === this.lastFaultKey) {
      return;
    }
    this.lastFaultKey = key;

    this.faultResultBox.replaceChildren();
    this.faultStepsBody.replaceChildren();

    if (!sim) {
      const hint = document.createElement("div");
      hint.className = "wal-empty mono";
      hint.textContent =
        "Inject a single-bit flip or torn tail into an isolated segment copy to watch CRC32 detection & WAL replay.";
      this.faultResultBox.appendChild(hint);

      const tr = document.createElement("tr");
      const td = document.createElement("td");
      td.colSpan = 5;
      td.className = "table-empty";
      td.textContent = "No isolated replay trace yet.";
      tr.appendChild(td);
      this.faultStepsBody.appendChild(tr);
      return;
    }

    const summary = document.createElement("div");
    summary.className = "wal-fault-summary mono";
    const crcLine =
      sim.expected_crc32 !== null && sim.observed_crc32 !== null
        ? ` · stored ${formatHexU32(sim.expected_crc32)} != computed ${formatHexU32(sim.observed_crc32)}`
        : " · truncated frame boundary";
    summary.textContent = `ISOLATED COPY (live WAL intact) · seg #${sim.segment_id} seq #${sim.target_seq} @ +0x${sim.mutated_offset.toString(16)} (0x${sim.byte_before.toString(16).padStart(2, "0")} -> 0x${sim.byte_after.toString(16).padStart(2, "0")}) · recovered ${sim.valid_frames_recovered}/${sim.total_frames_before} frames · truncated ${sim.truncated_bytes} B in ${formatLatencyUs(sim.replay_us)}${crcLine}`;
    this.faultResultBox.appendChild(summary);

    for (const step of sim.steps) {
      const tr = document.createElement("tr");
      const statusCls =
        step.status === "valid" ? "term-badge term-ok mono" : "term-badge term-err mono";

      const tdIdx = document.createElement("td");
      tdIdx.className = "mono";
      tdIdx.textContent = `#${step.frame_index}`;

      const tdOff = document.createElement("td");
      tdOff.className = "mono";
      tdOff.textContent = `+0x${step.offset.toString(16)} (${step.frame_len} B)`;

      const tdKey = document.createElement("td");
      tdKey.className = "mono";
      tdKey.textContent = step.key ?? "<corrupt/torn>";

      const tdCrc = document.createElement("td");
      tdCrc.className = "mono";
      tdCrc.textContent =
        step.stored_crc32 !== null ? formatHexU32(step.stored_crc32) : "N/A";

      const tdStatus = document.createElement("td");
      const pill = document.createElement("span");
      pill.className = statusCls;
      pill.textContent = step.status.toUpperCase();
      tdStatus.appendChild(pill);

      tr.append(tdIdx, tdOff, tdKey, tdCrc, tdStatus);
      this.faultStepsBody.appendChild(tr);
    }
  }

  private renderHexInspector(frame: WalFrameDetail, fault: WalFaultSimulation | null): void {
    const showFaultHex = fault !== null && fault.damaged_frame_hex.length > 0;
    const hex = showFaultHex ? fault.damaged_frame_hex : frame.frame_hex;
    const baseOff = showFaultHex ? fault.corrupt_offset : frame.summary.offset;
    const damagedRel = showFaultHex ? fault.damaged_rel_offset : null;
    const key = showFaultHex
      ? `fault:${fault.target_seq}:${fault.mutated_offset}:${hex}`
      : `frame:${frame.summary.seq}:${hex}`;
    if (key === this.lastHexKey) {
      return;
    }
    this.lastHexKey = key;

    if (showFaultHex) {
      this.hexTitle.textContent = `Damaged Isolated Copy — seq #${fault.target_seq} (${fault.fault})`;
      this.hexMeta.textContent = `seg #${fault.segment_id} · base +0x${baseOff.toString(16)} · mutated +0x${fault.mutated_offset.toString(16)} · ${hex.length / 2} B`;
    } else {
      this.hexTitle.textContent = `Frame #${frame.summary.seq} — "${frame.summary.key}"`;
      this.hexMeta.textContent = `seg #${frame.summary.segment_id} · +0x${frame.summary.offset.toString(16)} · ${frame.summary.frame_len} B · CRC ${formatHexU32(frame.summary.crc32)}`;
    }

    let keyOffset = frame.key_offset;
    let keyLen = frame.key_len;
    let valueOffset = frame.value_offset;
    let valLen = frame.value_len;
    if (showFaultHex) {
      const parsed = parseDamagedFrameLengths(hex);
      keyOffset = WAL_FRAME_HEADER_BYTES;
      keyLen = parsed.keyLen;
      valueOffset = WAL_FRAME_HEADER_BYTES + parsed.keyLen;
      valLen = parsed.valLen;
    }
    const rows = buildHexRows(
      hex,
      baseOff,
      keyOffset,
      keyLen,
      valueOffset,
      valLen,
      damagedRel,
    );

    this.hexBody.replaceChildren();
    for (const row of rows) {
      const line = document.createElement("div");
      line.className = "hex-row mono";

      const offSpan = document.createElement("span");
      offSpan.className = "hex-offset";
      offSpan.textContent = `0x${row.rowOffset.toString(16).padStart(6, "0")}`;

      const bytesWrap = document.createElement("span");
      bytesWrap.className = "hex-bytes";
      for (const cell of row.cells) {
        const b = document.createElement("span");
        b.className = `hex-byte hex-${cell.region}`;
        b.textContent = cell.hex;
        b.title = `rel +${cell.relOffset} (${cell.region})`;
        bytesWrap.appendChild(b);
      }

      const asciiSpan = document.createElement("span");
      asciiSpan.className = "hex-ascii";
      asciiSpan.textContent = row.cells.map((c) => c.ascii).join("");

      line.append(offSpan, bytesWrap, asciiSpan);
      this.hexBody.appendChild(line);
    }
  }
}
