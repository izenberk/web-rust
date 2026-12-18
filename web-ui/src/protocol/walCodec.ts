import type { WalAppendOutcome } from "../generated/protocol/WalAppendOutcome";
import type { WalAppendRequest } from "../generated/protocol/WalAppendRequest";
import type { WalFaultKind } from "../generated/protocol/WalFaultKind";
import type { WalFaultSimRequest } from "../generated/protocol/WalFaultSimRequest";
import type { WalFaultSimulation } from "../generated/protocol/WalFaultSimulation";
import type { WalFrameDetail } from "../generated/protocol/WalFrameDetail";
import type { WalFrameSummary } from "../generated/protocol/WalFrameSummary";
import type { WalInspectFrameRequest } from "../generated/protocol/WalInspectFrameRequest";
import type { WalLookupOutcome } from "../generated/protocol/WalLookupOutcome";
import type { WalLookupRequest } from "../generated/protocol/WalLookupRequest";
import type { WalLookupStatus } from "../generated/protocol/WalLookupStatus";
import type { WalReplayStep } from "../generated/protocol/WalReplayStep";
import type { WalReplayStepStatus } from "../generated/protocol/WalReplayStepStatus";
import type { WalStateSnapshot } from "../generated/protocol/WalStateSnapshot";
import type { CodecError, CodecErrorCode, Result } from "./codec";
import {
  MAX_SAFE_JS_INT,
  WAL_BLOOM_BITS,
  WAL_BLOOM_HASHES,
  WAL_FRAME_HEADER_BYTES,
  WAL_MAX_FRAME_BYTES,
  WAL_MAX_HEX_CHARS,
  WAL_MAX_KEY_BYTES,
  WAL_MAX_REPLAY_STEPS,
  WAL_MAX_SEGMENTS,
  WAL_MAX_VALUE_BYTES,
  WAL_MIN_KEY_BYTES,
  WAL_MIN_VALUE_BYTES,
  WAL_RECENT_FRAMES_CAP,
  WAL_SEGMENT_MAX_BYTES,
} from "./constants";

const WAL_FAULT_KINDS = new Set<WalFaultKind>([
  "bit_flip_payload",
  "bit_flip_header",
  "torn_write_tail",
]);

const WAL_LOOKUP_STATUSES = new Set<WalLookupStatus>([
  "bloom_rejected",
  "bloom_false_positive",
  "disk_hit",
]);

const WAL_REPLAY_STATUSES = new Set<WalReplayStepStatus>([
  "valid",
  "corrupt_crc",
  "torn_tail",
  "invalid_header",
]);

const HEX_RE = /^[0-9a-fA-F]*$/;
const MAX_U32 = 0xffff_ffff;

function ok<T>(value: T): Result<T, CodecError> {
  return { ok: true, value };
}

function err<T = never>(code: CodecErrorCode, detail: string): Result<T, CodecError> {
  return { ok: false, error: { code, detail } };
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function isNonNegSafeInt(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= MAX_SAFE_JS_INT;
}

function isU32(v: unknown): v is number {
  return typeof v === "number" && Number.isSafeInteger(v) && v >= 0 && v <= MAX_U32;
}

function isPrintableAscii(s: string): boolean {
  for (let i = 0; i < s.length; i += 1) {
    const code = s.charCodeAt(i);
    if (code < 0x20 || code > 0x7e) {
      return false;
    }
  }
  return true;
}

function validateAsciiString(
  field: string,
  raw: unknown,
  min: number,
  max: number,
): Result<string, CodecError> {
  if (typeof raw !== "string") {
    return err("invalid_schema", `${field} must be a string`);
  }
  if (!isPrintableAscii(raw)) {
    return err("out_of_bounds", `${field} must contain printable ASCII characters only (0x20..=0x7E)`);
  }
  const trimmed = raw.replace(/^ +| +$/g, "");
  if (trimmed.length < min || trimmed.length > max) {
    return err("out_of_bounds", `${field} must be ${min}..=${max} printable ASCII characters`);
  }
  return ok(trimmed);
}

export function validateWalAppendRequest(
  req: WalAppendRequest,
): Result<WalAppendRequest, CodecError> {
  const key = validateAsciiString("key", req.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES);
  if (!key.ok) {
    return key;
  }
  const value = validateAsciiString("value", req.value, WAL_MIN_VALUE_BYTES, WAL_MAX_VALUE_BYTES);
  if (!value.ok) {
    return value;
  }
  return ok({ key: key.value, value: value.value });
}

export function validateWalLookupRequest(
  req: WalLookupRequest,
): Result<WalLookupRequest, CodecError> {
  const key = validateAsciiString("key", req.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES);
  if (!key.ok) {
    return key;
  }
  return ok({ key: key.value });
}

export function validateWalInspectFrameRequest(
  req: WalInspectFrameRequest,
): Result<WalInspectFrameRequest, CodecError> {
  if (!isNonNegSafeInt(req.seq) || req.seq < 1) {
    return err("out_of_bounds", "seq must be >= 1");
  }
  return ok({ seq: req.seq });
}

export function validateWalFaultSimRequest(
  req: WalFaultSimRequest,
): Result<WalFaultSimRequest, CodecError> {
  if (typeof req.fault !== "string" || !WAL_FAULT_KINDS.has(req.fault as WalFaultKind)) {
    return err("invalid_schema", "unsupported WAL fault mode");
  }
  if (req.target_seq !== null && (!isNonNegSafeInt(req.target_seq) || req.target_seq < 1)) {
    return err("out_of_bounds", "target_seq must be null or >= 1");
  }
  return ok({ fault: req.fault as WalFaultKind, target_seq: req.target_seq });
}

export function parseWalFrameSummary(raw: unknown): Result<WalFrameSummary, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "wal frame summary must be an object");
  }
  const { seq, segment_id, offset, frame_len, crc32, timestamp_ms, key, value } = raw;
  if (
    !isNonNegSafeInt(seq) ||
    seq < 1 ||
    !isU32(segment_id) ||
    !isU32(offset) ||
    !isNonNegSafeInt(frame_len) ||
    !isU32(crc32) ||
    !isNonNegSafeInt(timestamp_ms)
  ) {
    return err("invalid_schema", "invalid wal frame summary numeric fields");
  }
  const minFrameLen = WAL_FRAME_HEADER_BYTES + WAL_MIN_KEY_BYTES + WAL_MIN_VALUE_BYTES;
  if (frame_len < minFrameLen || frame_len > WAL_MAX_FRAME_BYTES) {
    return err("out_of_bounds", "wal frame_len out of bounds");
  }
  const k = validateAsciiString("key", key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES);
  if (!k.ok) {
    return k;
  }
  const v = validateAsciiString("value", value, WAL_MIN_VALUE_BYTES, WAL_MAX_VALUE_BYTES);
  if (!v.ok) {
    return v;
  }
  if (k.value !== key || v.value !== value) {
    return err("invalid_schema", "wal frame summary key/value must be canonically trimmed");
  }
  if (frame_len !== WAL_FRAME_HEADER_BYTES + k.value.length + v.value.length) {
    return err("out_of_bounds", "wal frame_len mismatches header + key + value length");
  }
  return ok({
    seq,
    segment_id,
    offset,
    frame_len,
    crc32,
    timestamp_ms,
    key: k.value,
    value: v.value,
  });
}

export function parseWalFrameDetail(raw: unknown): Result<WalFrameDetail, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "wal frame detail must be an object");
  }
  const summary = parseWalFrameSummary(raw.summary);
  if (!summary.ok) {
    return summary;
  }
  const { frame_hex, key_offset, key_len, value_offset, value_len } = raw;
  const expectedHexLen = summary.value.frame_len * 2;
  if (
    typeof frame_hex !== "string" ||
    frame_hex.length !== expectedHexLen ||
    frame_hex.length > WAL_MAX_HEX_CHARS ||
    !HEX_RE.test(frame_hex) ||
    key_offset !== WAL_FRAME_HEADER_BYTES ||
    key_len !== summary.value.key.length ||
    value_offset !== WAL_FRAME_HEADER_BYTES + summary.value.key.length ||
    value_len !== summary.value.value.length
  ) {
    return err("invalid_schema", "invalid wal frame detail hex/offsets");
  }
  return ok({
    summary: summary.value,
    frame_hex,
    key_offset,
    key_len,
    value_offset,
    value_len,
  });
}

export function parseWalStateSnapshot(raw: unknown): Result<WalStateSnapshot, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "wal_snapshot payload must be an object");
  }
  const {
    active_segment_id,
    active_segment_bytes,
    segment_max_bytes,
    segment_count,
    max_segments,
    total_disk_bytes,
    total_frames,
    live_keys,
    rotation_count,
    bloom_bits,
    bloom_hashes,
    bloom_set_bits,
    bloom_fpr_x10000,
    last_write_us,
    last_fsync_us,
    recent_frames,
  } = raw;
  if (
    !isU32(active_segment_id) ||
    !isU32(active_segment_bytes) ||
    !isU32(segment_max_bytes) ||
    !isNonNegSafeInt(segment_count) ||
    !isNonNegSafeInt(max_segments) ||
    !isU32(total_disk_bytes) ||
    !isNonNegSafeInt(total_frames) ||
    !isU32(live_keys) ||
    !isU32(rotation_count) ||
    !isU32(bloom_bits) ||
    !isNonNegSafeInt(bloom_hashes) ||
    !isU32(bloom_set_bits) ||
    !isU32(bloom_fpr_x10000) ||
    !isNonNegSafeInt(last_write_us) ||
    !isNonNegSafeInt(last_fsync_us) ||
    !Array.isArray(recent_frames)
  ) {
    return err("invalid_schema", "invalid wal_snapshot field types");
  }
  if (segment_max_bytes < 1 || segment_max_bytes > WAL_SEGMENT_MAX_BYTES) {
    return err("out_of_bounds", "wal segment_max_bytes out of bounds");
  }
  if (max_segments < 1 || max_segments > WAL_MAX_SEGMENTS) {
    return err("out_of_bounds", "wal max_segments out of bounds");
  }
  if (bloom_bits !== WAL_BLOOM_BITS || bloom_hashes !== WAL_BLOOM_HASHES) {
    return err("out_of_bounds", "wal bloom parameters mismatch");
  }
  if (bloom_set_bits > WAL_BLOOM_BITS || bloom_fpr_x10000 > 10_000) {
    return err("out_of_bounds", "wal bloom fill metrics out of bounds");
  }
  if (recent_frames.length > WAL_RECENT_FRAMES_CAP) {
    return err("out_of_bounds", "wal recent_frames exceeds cap");
  }
  const parsedFrames: WalFrameSummary[] = [];
  for (const item of recent_frames) {
    const f = parseWalFrameSummary(item);
    if (!f.ok) {
      return f;
    }
    parsedFrames.push(f.value);
  }
  return ok({
    active_segment_id,
    active_segment_bytes,
    segment_max_bytes,
    segment_count,
    max_segments,
    total_disk_bytes,
    total_frames,
    live_keys,
    rotation_count,
    bloom_bits,
    bloom_hashes,
    bloom_set_bits,
    bloom_fpr_x10000,
    last_write_us,
    last_fsync_us,
    recent_frames: parsedFrames,
  });
}

export function parseWalAppendOutcome(raw: unknown): Result<WalAppendOutcome, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "wal_append_result must be an object");
  }
  const frame = parseWalFrameDetail(raw.frame);
  if (!frame.ok) {
    return frame;
  }
  const { write_us, fsync_us, rotated, evicted_segments } = raw;
  if (
    !isNonNegSafeInt(write_us) ||
    !isNonNegSafeInt(fsync_us) ||
    typeof rotated !== "boolean" ||
    !isNonNegSafeInt(evicted_segments)
  ) {
    return err("invalid_schema", "invalid wal_append_result fields");
  }
  return ok({
    frame: frame.value,
    write_us,
    fsync_us,
    rotated,
    evicted_segments,
  });
}

export function parseWalLookupOutcome(raw: unknown): Result<WalLookupOutcome, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "wal_lookup_result must be an object");
  }
  const key = validateAsciiString("key", raw.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES);
  if (!key.ok) {
    return key;
  }
  const { status, disk_reads, elapsed_us, disk_read_us, bloom_probe_indices, crc_verified, frame } =
    raw;
  if (
    typeof status !== "string" ||
    !WAL_LOOKUP_STATUSES.has(status as WalLookupStatus) ||
    !isNonNegSafeInt(disk_reads) ||
    !isNonNegSafeInt(elapsed_us) ||
    !isNonNegSafeInt(disk_read_us) ||
    !Array.isArray(bloom_probe_indices) ||
    bloom_probe_indices.length !== WAL_BLOOM_HASHES ||
    typeof crc_verified !== "boolean"
  ) {
    return err("invalid_schema", "invalid wal_lookup_result fields");
  }
  const indices: number[] = [];
  for (const idx of bloom_probe_indices) {
    if (!isNonNegSafeInt(idx) || idx >= WAL_BLOOM_BITS) {
      return err("out_of_bounds", "bloom probe index out of bounds");
    }
    indices.push(idx);
  }
  let parsedFrame: WalFrameDetail | null = null;
  if (frame !== null && frame !== undefined) {
    const f = parseWalFrameDetail(frame);
    if (!f.ok) {
      return f;
    }
    parsedFrame = f.value;
  }
  return ok({
    key: key.value,
    status: status as WalLookupStatus,
    disk_reads,
    elapsed_us,
    disk_read_us,
    bloom_probe_indices: indices,
    crc_verified,
    frame: parsedFrame,
  });
}

export function parseWalFaultSimulation(raw: unknown): Result<WalFaultSimulation, CodecError> {
  if (!isRecord(raw)) {
    return err("invalid_schema", "wal_fault_result must be an object");
  }
  const {
    fault,
    segment_id,
    target_seq,
    mutated_offset,
    byte_before,
    byte_after,
    bit_index,
    total_frames_before,
    valid_frames_recovered,
    corrupt_offset,
    truncated_bytes,
    expected_crc32,
    observed_crc32,
    replay_us,
    steps,
    damaged_frame_hex,
    damaged_rel_offset,
  } = raw;
  if (
    typeof fault !== "string" ||
    !WAL_FAULT_KINDS.has(fault as WalFaultKind) ||
    !isU32(segment_id) ||
    !isNonNegSafeInt(target_seq) ||
    !isU32(mutated_offset) ||
    !isNonNegSafeInt(byte_before) ||
    byte_before > 255 ||
    !isNonNegSafeInt(byte_after) ||
    byte_after > 255 ||
    !isNonNegSafeInt(bit_index) ||
    bit_index >= 8 ||
    !isU32(total_frames_before) ||
    !isU32(valid_frames_recovered) ||
    !isU32(corrupt_offset) ||
    !isU32(truncated_bytes) ||
    (expected_crc32 !== null && !isU32(expected_crc32)) ||
    (observed_crc32 !== null && !isU32(observed_crc32)) ||
    !isNonNegSafeInt(replay_us) ||
    !Array.isArray(steps) ||
    steps.length > WAL_MAX_REPLAY_STEPS ||
    typeof damaged_frame_hex !== "string" ||
    damaged_frame_hex.length > WAL_MAX_HEX_CHARS ||
    damaged_frame_hex.length % 2 !== 0 ||
    !HEX_RE.test(damaged_frame_hex) ||
    (damaged_rel_offset !== null && !isNonNegSafeInt(damaged_rel_offset))
  ) {
    return err("invalid_schema", "invalid wal_fault_result fields");
  }
  const parsedSteps: WalReplayStep[] = [];
  for (const s of steps) {
    if (
      !isRecord(s) ||
      !isNonNegSafeInt(s.frame_index) ||
      !isU32(s.offset) ||
      !isNonNegSafeInt(s.frame_len) ||
      typeof s.status !== "string" ||
      !WAL_REPLAY_STATUSES.has(s.status as WalReplayStepStatus) ||
      (s.stored_crc32 !== null && !isU32(s.stored_crc32)) ||
      (s.computed_crc32 !== null && !isU32(s.computed_crc32)) ||
      (s.key !== null && typeof s.key !== "string")
    ) {
      return err("invalid_schema", "invalid wal replay step");
    }
    let parsedKey: string | null = null;
    if (s.key !== null) {
      const kRes = validateAsciiString("step.key", s.key, WAL_MIN_KEY_BYTES, WAL_MAX_KEY_BYTES);
      if (!kRes.ok) {
        return kRes;
      }
      parsedKey = kRes.value;
    }
    parsedSteps.push({
      frame_index: s.frame_index,
      offset: s.offset,
      frame_len: s.frame_len,
      status: s.status as WalReplayStepStatus,
      stored_crc32: s.stored_crc32,
      computed_crc32: s.computed_crc32,
      key: parsedKey,
    });
  }
  return ok({
    fault: fault as WalFaultKind,
    segment_id,
    target_seq,
    mutated_offset,
    byte_before,
    byte_after,
    bit_index,
    total_frames_before,
    valid_frames_recovered,
    corrupt_offset,
    truncated_bytes,
    expected_crc32,
    observed_crc32,
    replay_us,
    steps: parsedSteps,
    damaged_frame_hex,
    damaged_rel_offset,
  });
}
