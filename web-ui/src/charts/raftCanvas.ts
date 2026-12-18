import type { RaftNodeView } from "../generated/protocol/RaftNodeView";
import type { RaftPacketView } from "../generated/protocol/RaftPacketView";
import type { RaftStateSnapshot } from "../generated/protocol/RaftStateSnapshot";

export interface NodePoint {
  readonly nodeId: number;
  readonly x: number;
  readonly y: number;
}

interface Surface {
  readonly ctx: CanvasRenderingContext2D;
  readonly width: number;
  readonly height: number;
}

function prepareHiDpiCanvas(
  canvas: HTMLCanvasElement,
  fallbackW: number,
  fallbackH: number,
): Surface | null {
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    return null;
  }
  const rawDpr = typeof window !== "undefined" ? window.devicePixelRatio : 1;
  const dpr = Number.isFinite(rawDpr) ? Math.max(1, Math.min(rawDpr, 2)) : 1;
  const rect = canvas.getBoundingClientRect();
  const cssW = Math.max(1, Math.round(rect.width || fallbackW));
  const cssH = Math.max(1, Math.round(rect.height || fallbackH));
  const targetW = Math.round(cssW * dpr);
  const targetH = Math.round(cssH * dpr);

  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }
  ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
  ctx.clearRect(0, 0, cssW, cssH);
  return { ctx, width: cssW, height: cssH };
}

/**
 * Pure deterministic layout computing 5-node positions.
 *
 * - Normal mode: balanced pentagon around canvas center.
 * - Split 3-vs-2 partition mode: group 0 (3-node majority) neatly arranged on the left,
 *   group 1 (2-node minority) isolated on the right of a visible dashed crimson partition wall.
 */
export function computeRaftNodePositions(
  nodes: readonly RaftNodeView[],
  width: number,
  height: number,
  partitionActive: boolean,
): Map<number, NodePoint> {
  const positions = new Map<number, NodePoint>();
  if (partitionActive) {
    const maj = nodes.filter((n) => n.partition_group === 0);
    const min = nodes.filter((n) => n.partition_group === 1);
    const leftX = width * 0.27;
    const rightX = width * 0.77;
    const majSpreadX = Math.min(82, width * 0.14);
    const majOffsets: readonly [number, number][] = [
      [leftX, height * 0.26],
      [leftX - majSpreadX, height * 0.72],
      [leftX + majSpreadX, height * 0.72],
    ];
    maj.forEach((n, idx) => {
      const pt = majOffsets[idx] ?? [leftX, height * 0.5];
      positions.set(n.node_id, { nodeId: n.node_id, x: pt[0], y: pt[1] });
    });

    const minOffsets: readonly [number, number][] = [
      [rightX, height * 0.34],
      [rightX, height * 0.72],
    ];
    min.forEach((n, idx) => {
      const pt = minOffsets[idx] ?? [rightX, height * 0.5];
      positions.set(n.node_id, { nodeId: n.node_id, x: pt[0], y: pt[1] });
    });
    return positions;
  }

  const cx = width * 0.5;
  const cy = height * 0.53;
  const rx = Math.min(width * 0.36, 210);
  const ry = Math.min(height * 0.37, 108);

  nodes.forEach((n, idx) => {
    const angle = -Math.PI / 2 + (idx * 2 * Math.PI) / 5;
    positions.set(n.node_id, {
      nodeId: n.node_id,
      x: cx + Math.cos(angle) * rx,
      y: cy + Math.sin(angle) * ry,
    });
  });
  return positions;
}

/**
 * Clamped linear interpolation progress (`0..1`) of an in-flight virtual packet at `tickMs`.
 */
export function packetProgress(pkt: RaftPacketView, tickMs: number): number {
  const span = Math.max(1, pkt.deliver_at_ms - pkt.sent_at_ms);
  const raw = (tickMs - pkt.sent_at_ms) / span;
  return Math.max(0.08, Math.min(0.92, raw));
}

function packetVisualStyle(pkt: RaftPacketView): { readonly color: string; readonly tag: string } {
  switch (pkt.kind) {
    case "request_vote":
      return { color: "#f59e0b", tag: "RV" };
    case "request_vote_reply":
      return {
        color: pkt.granted_or_ok ? "#fbbf24" : "#94a3b8",
        tag: pkt.granted_or_ok ? "V+" : "V-",
      };
    case "append_entries":
      return {
        color: pkt.entries_count > 0 ? "#34d399" : "#38bdf8",
        tag: pkt.entries_count > 0 ? `AE+${pkt.entries_count}` : "HB",
      };
    case "append_entries_reply":
      return {
        color: pkt.granted_or_ok ? "#10b981" : "#f43f5e",
        tag: pkt.granted_or_ok ? "OK" : "NO",
      };
  }
}

function roleColors(node: RaftNodeView): {
  readonly fill: string;
  readonly stroke: string;
  readonly badge: string;
  readonly label: string;
} {
  if (!node.alive) {
    return {
      fill: "rgba(30, 41, 59, 0.55)",
      stroke: "#f43f5e",
      badge: "#fb7185",
      label: "DEAD",
    };
  }
  switch (node.role) {
    case "leader":
      return {
        fill: "rgba(16, 185, 129, 0.22)",
        stroke: "#10b981",
        badge: "#34d399",
        label: "LEADER",
      };
    case "candidate":
      return {
        fill: "rgba(245, 158, 11, 0.22)",
        stroke: "#f59e0b",
        badge: "#fbbf24",
        label: "CANDIDATE",
      };
    case "follower":
      return {
        fill: "rgba(56, 189, 248, 0.14)",
        stroke: "#38bdf8",
        badge: "#7dd3fc",
        label: "FOLLOWER",
      };
  }
}

/**
 * Renders the 5-node Raft topology, virtual network links, partition wall, election progress arcs,
 * and live in-flight RPC packets onto a HiDPI `<canvas>`.
 */
export function drawRaftTopologyCanvas(
  canvas: HTMLCanvasElement,
  snap: RaftStateSnapshot,
): void {
  const surface = prepareHiDpiCanvas(canvas, 640, 290);
  if (!surface) {
    return;
  }
  const { ctx, width, height } = surface;
  const positions = computeRaftNodePositions(snap.nodes, width, height, snap.partition_active);

  // Subtle background grid backdrop
  ctx.fillStyle = "#080b10";
  ctx.fillRect(0, 0, width, height);

  // Draw virtual mesh links between all node pairs
  ctx.lineWidth = 1;
  for (let i = 0; i < snap.nodes.length; i += 1) {
    const a = snap.nodes[i];
    if (!a) continue;
    const pa = positions.get(a.node_id);
    if (!pa) continue;
    for (let j = i + 1; j < snap.nodes.length; j += 1) {
      const b = snap.nodes[j];
      if (!b) continue;
      const pb = positions.get(b.node_id);
      if (!pb) continue;
      const severed = snap.partition_active && a.partition_group !== b.partition_group;
      const deadLink = !a.alive || !b.alive;

      ctx.beginPath();
      if (severed) {
        ctx.setLineDash([4, 6]);
        ctx.strokeStyle = "rgba(244, 63, 94, 0.18)";
      } else if (deadLink) {
        ctx.setLineDash([2, 4]);
        ctx.strokeStyle = "rgba(100, 116, 139, 0.18)";
      } else {
        ctx.setLineDash([]);
        ctx.strokeStyle = "rgba(148, 163, 184, 0.2)";
      }
      ctx.moveTo(pa.x, pa.y);
      ctx.lineTo(pb.x, pb.y);
      ctx.stroke();
    }
  }
  ctx.setLineDash([]);

  // Partition boundary wall when 3-vs-2 split is active
  if (snap.partition_active) {
    const wallX = Math.round(width * 0.56);
    ctx.save();
    ctx.strokeStyle = "rgba(244, 63, 94, 0.85)";
    ctx.lineWidth = 2;
    ctx.setLineDash([8, 6]);
    ctx.beginPath();
    ctx.moveTo(wallX, 16);
    ctx.lineTo(wallX, height - 16);
    ctx.stroke();
    ctx.restore();

    ctx.font = "600 10px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.textAlign = "center";
    ctx.fillStyle = "#34d399";
    ctx.fillText("MAJORITY (3 NODES · QUORUM)", width * 0.28, 16);
    ctx.fillStyle = "#fb7185";
    ctx.fillText("MINORITY (2 NODES · NO QUORUM)", width * 0.78, 16);
    ctx.fillStyle = "#f43f5e";
    ctx.fillText("SPLIT", wallX, height - 8);
  } else {
    ctx.font = "600 10px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.textAlign = "left";
    ctx.fillStyle = "#94a3b8";
    const faultSuffix =
      snap.delay_ms > 0 || snap.drop_rate_pct > 0
        ? ` · FAULTS: +${snap.delay_ms}ms / ${snap.drop_rate_pct}% drop`
        : " · FULL MESH (QUORUM 3/5)";
    ctx.fillText(`VIRTUAL ROUTER · t=${snap.tick_ms}ms${faultSuffix}`, 14, 16);
  }

  // Draw in-flight RPC packets along edges
  ctx.font = "700 9px ui-monospace, SFMono-Regular, Menlo, monospace";
  ctx.textAlign = "center";
  ctx.textBaseline = "middle";
  for (const pkt of snap.inflight_packets) {
    const pf = positions.get(pkt.from);
    const pt = positions.get(pkt.to);
    if (!pf || !pt) continue;
    const t = packetProgress(pkt, snap.tick_ms);
    const x = pf.x + (pt.x - pf.x) * t;
    const y = pf.y + (pt.y - pf.y) * t;
    const style = packetVisualStyle(pkt);

    ctx.beginPath();
    ctx.fillStyle = style.color;
    ctx.arc(x, y, 5.5, 0, Math.PI * 2);
    ctx.fill();

    ctx.fillStyle = "#080b10";
    ctx.fillText(style.tag.slice(0, 2), x, y + 0.5);
  }

  // Draw the 5 Raft nodes
  const radius = Math.min(31, Math.max(24, Math.min(width, height) * 0.11));
  for (const node of snap.nodes) {
    const pt = positions.get(node.node_id);
    if (!pt) continue;
    const palette = roleColors(node);

    // Election timeout radial progress arc for alive Follower / Candidate
    if (node.alive && node.role !== "leader" && node.election_timeout_ms > 0) {
      const ratio = Math.max(0, Math.min(1, node.election_elapsed_ms / node.election_timeout_ms));
      ctx.beginPath();
      ctx.strokeStyle = "rgba(245, 158, 11, 0.55)";
      ctx.lineWidth = 3;
      ctx.arc(
        pt.x,
        pt.y,
        radius + 5,
        -Math.PI / 2,
        -Math.PI / 2 + Math.PI * 2 * ratio,
      );
      ctx.stroke();
    }

    // Leader halo ring
    if (node.alive && node.role === "leader") {
      ctx.beginPath();
      ctx.strokeStyle = "rgba(16, 185, 129, 0.35)";
      ctx.lineWidth = 4;
      ctx.arc(pt.x, pt.y, radius + 6, 0, Math.PI * 2);
      ctx.stroke();
    }

    // Main node circle
    ctx.beginPath();
    ctx.fillStyle = palette.fill;
    ctx.strokeStyle = palette.stroke;
    ctx.lineWidth = node.alive && node.role === "leader" ? 2.5 : 1.75;
    if (!node.alive) {
      ctx.setLineDash([4, 3]);
    }
    ctx.arc(pt.x, pt.y, radius, 0, Math.PI * 2);
    ctx.fill();
    ctx.stroke();
    ctx.setLineDash([]);

    // Node ID + Term + Commit labels
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    ctx.fillStyle = node.alive ? "#f8fafc" : "#94a3b8";
    ctx.font = "700 12px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(`N${node.node_id}`, pt.x, pt.y - 8);

    ctx.fillStyle = palette.badge;
    ctx.font = "700 9px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(palette.label, pt.x, pt.y + 4);

    ctx.fillStyle = "#cbd5e1";
    ctx.font = "500 9px ui-monospace, SFMono-Regular, Menlo, monospace";
    ctx.fillText(`T${node.term} · c${node.commit_index}/${node.last_log_index}`, pt.x, pt.y + 16);
  }
}
