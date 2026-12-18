import { describe, expect, it } from "vitest";
import {
  decodeServerEnvelope,
  encodeClientCommand,
  validateWalAppendRequest,
  validateWalLookupRequest,
} from "../protocol/codec";
import { PROTOCOL_VERSION, WAL_MAX_KEY_BYTES, WAL_MAX_VALUE_BYTES } from "../protocol/constants";
import { parseWalDeepLink } from "../router";
import {
  DEFAULT_WAL_BASELINE,
  DEFAULT_WAL_FRAME_DETAIL,
  crc32IeeeBytes,
  createInitialState,
  reduceState,
} from "../state/store";
import {
  buildHexRows,
  formatFprX10000,
  formatHexU32,
  parseDamagedFrameLengths,
} from "../ui/walView";

describe("Module 03 Binary WAL — Codec, Store, Deep-Link & Hex Inspector", () => {
  it("encodes valid WAL client commands and rejects empty/oversized/non-ASCII inputs", () => {
    const okAppend = encodeClientCommand({
      type: "wal_append",
      payload: { key: "  guest:key  ", value: "hello wal" },
    });
    expect(okAppend.ok).toBe(true);
    if (okAppend.ok) {
      expect(JSON.parse(okAppend.value)).toEqual({
        v: PROTOCOL_VERSION,
        msg: { type: "wal_append", payload: { key: "guest:key", value: "hello wal" } },
      });
    }

    expect(validateWalAppendRequest({ key: "   ", value: "ok" }).ok).toBe(false);
    expect(validateWalAppendRequest({ key: "k".repeat(WAL_MAX_KEY_BYTES + 1), value: "ok" }).ok).toBe(false);
    expect(validateWalAppendRequest({ key: "ok", value: "v".repeat(WAL_MAX_VALUE_BYTES + 1) }).ok).toBe(false);
    expect(validateWalAppendRequest({ key: "bad\nkey", value: "ok" }).ok).toBe(false);
    expect(validateWalAppendRequest({ key: "\n\tfoo\r", value: "ok" }).ok).toBe(false);
    expect(validateWalAppendRequest({ key: "\u00a0foo", value: "ok" }).ok).toBe(false);
    expect(validateWalAppendRequest({ key: "ok", value: "bar\u2003" }).ok).toBe(false);
    expect(validateWalLookupRequest({ key: "non-ascii-\u00e9" }).ok).toBe(false);

    expect(
      encodeClientCommand({ type: "wal_inspect_frame", payload: { seq: 0 } }).ok,
    ).toBe(false);
    expect(
      encodeClientCommand({
        type: "wal_simulate_fault",
        payload: { fault: "bit_flip_payload", target_seq: 2 },
      }).ok,
    ).toBe(true);
  });

  it("decodes all 5 WAL server messages and reduces store state cleanly", () => {
    let state = createInitialState({ tab: "binary_wal", docsSection: "arlog" });
    expect(state.walIsBaseline).toBe(true);
    expect(state.walSnapshot.total_frames).toBe(4);
    expect(state.walInspectedFrame.summary.key).toBe("wal:framing");

    const snapRaw = JSON.stringify({
      v: PROTOCOL_VERSION,
      seq: 1,
      ts_ms: 1_700_000_000_000,
      msg: { type: "wal_snapshot", payload: { ...DEFAULT_WAL_BASELINE, total_frames: 5, live_keys: 5 } },
    });
    const decodedSnap = decodeServerEnvelope(snapRaw);
    expect(decodedSnap.ok).toBe(true);
    if (decodedSnap.ok) {
      state = reduceState(state, { type: "server_envelope", envelope: decodedSnap.value, nowMs: 100 });
      expect(state.walIsBaseline).toBe(false);
      expect(state.walSnapshot.total_frames).toBe(5);
    }

    const lookupRaw = JSON.stringify({
      v: PROTOCOL_VERSION,
      seq: 2,
      ts_ms: 1_700_000_000_050,
      msg: {
        type: "wal_lookup_result",
        payload: {
          key: "missing:probe",
          status: "bloom_rejected",
          disk_reads: 0,
          elapsed_us: 4,
          disk_read_us: 0,
          bloom_probe_indices: [12, 405, 1988, 4096, 7900],
          crc_verified: false,
          frame: null,
        },
      },
    });
    const decodedLookup = decodeServerEnvelope(lookupRaw);
    expect(decodedLookup.ok).toBe(true);
    if (decodedLookup.ok) {
      state = reduceState(state, { type: "server_envelope", envelope: decodedLookup.value, nowMs: 150 });
      expect(state.walLastLookup?.status).toBe("bloom_rejected");
      expect(state.walLastLookup?.disk_reads).toBe(0);
    }

    const faultRaw = JSON.stringify({
      v: PROTOCOL_VERSION,
      seq: 3,
      ts_ms: 1_700_000_000_100,
      msg: {
        type: "wal_fault_result",
        payload: {
          fault: "bit_flip_payload",
          segment_id: 1,
          target_seq: 2,
          mutated_offset: 129,
          byte_before: 0x31,
          byte_after: 0x30,
          bit_index: 0,
          total_frames_before: 4,
          valid_frames_recovered: 1,
          corrupt_offset: 100,
          truncated_bytes: 296,
          expected_crc32: 0x11223344,
          observed_crc32: 0x55667788,
          replay_us: 22,
          steps: [
            {
              frame_index: 0,
              offset: 0,
              frame_len: 100,
              status: "valid",
              stored_crc32: 0x5c2011a8,
              computed_crc32: 0x5c2011a8,
              key: "arch:runtime",
            },
            {
              frame_index: 1,
              offset: 100,
              frame_len: 99,
              status: "corrupt_crc",
              stored_crc32: 0x11223344,
              computed_crc32: 0x55667788,
              key: "wal:framing",
            },
          ],
          damaged_frame_hex: DEFAULT_WAL_FRAME_DETAIL.frame_hex,
          damaged_rel_offset: 29,
        },
      },
    });
    const decodedFault = decodeServerEnvelope(faultRaw);
    expect(decodedFault.ok).toBe(true);
    if (decodedFault.ok) {
      state = reduceState(state, { type: "server_envelope", envelope: decodedFault.value, nowMs: 200 });
      expect(state.walLastFault?.valid_frames_recovered).toBe(1);
      expect(state.notice?.text).toContain("live WAL untouched");
    }

    const notFoundRaw = JSON.stringify({
      v: PROTOCOL_VERSION,
      seq: 4,
      ts_ms: 1_700_000_000_120,
      msg: { type: "job_rejected", payload: { code: "wal_not_found", retry_after_ms: null } },
    });
    const decodedRej = decodeServerEnvelope(notFoundRaw);
    expect(decodedRej.ok).toBe(true);
  });

  it("parses /lab?tab=wal deep-links safely", () => {
    expect(parseWalDeepLink("?tab=wal")).toBe(true);
    expect(parseWalDeepLink("?tab=binary_wal")).toBe(true);
    expect(parseWalDeepLink("?tab=storage")).toBe(true);
    expect(parseWalDeepLink("?tab=sympathy")).toBe(false);
    expect(parseWalDeepLink("")).toBe(false);
  });

  it("classifies exact Binary WAL header, payload, and corrupt byte offsets for Hex Inspector", () => {
    const f = DEFAULT_WAL_FRAME_DETAIL;
    const rows = buildHexRows(
      f.frame_hex,
      f.summary.offset,
      f.key_offset,
      f.key_len,
      f.value_offset,
      f.value_len,
      20,
    );
    expect(rows.length).toBeGreaterThan(1);
    const flat = rows.flatMap((r) => r.cells);
    expect(flat.length).toBe(f.summary.frame_len);
    expect(flat[0]?.region).toBe("crc");
    expect(flat[3]?.region).toBe("crc");
    expect(flat[4]?.region).toBe("ts");
    expect(flat[11]?.region).toBe("ts");
    expect(flat[12]?.region).toBe("klen");
    expect(flat[14]?.region).toBe("vlen");
    expect(flat[18]?.region).toBe("key");
    expect(flat[20]?.region).toBe("corrupt");
    expect(flat[f.value_offset]?.region).toBe("val");
    expect(formatHexU32(0x00ab_cdef)).toBe("0x00abcdef");
    expect(formatFprX10000(125)).toBe("1.25%");

    // Red-team regression: damaged frame hex preserves key_len/val_len coloring and baseline CRC32 is authentic.
    const parsedLens = parseDamagedFrameLengths(f.frame_hex);
    expect(parsedLens.keyLen).toBe(f.key_len);
    expect(parsedLens.valLen).toBe(f.value_len);
    expect(DEFAULT_WAL_BASELINE.total_disk_bytes).toBe(402);
    expect(crc32IeeeBytes(new TextEncoder().encode("123456789"))).toBe(0xcbf4_3926);

    const frameBytes = new Uint8Array(f.frame_hex.length / 2);
    for (let i = 0; i < frameBytes.length; i += 1) {
      frameBytes[i] = Number.parseInt(f.frame_hex.slice(i * 2, i * 2 + 2), 16);
    }
    expect(crc32IeeeBytes(frameBytes.subarray(4))).toBe(f.summary.crc32);
  });
});
