import { MissionControlWsClient, resolveWebSocketUrl } from "./net/wsClient";
import {
  parseLabPresetQuery,
  parseRaftDeepLink,
  parseSympathyDeepLink,
  parseWalDeepLink,
} from "./router";
import {
  DEFAULT_SLOT_A_BASELINE,
  DEFAULT_SYMPATHY_BASELINE,
  createInitialState,
  reduceState,
  type MissionControlState,
  type StoreEvent,
} from "./state/store";
import { MissionControlView } from "./ui/missionControlView";
import { initialTraceDrawerOpenForViewport } from "./ui/responsive";

function bootstrap(): void {
  const raftDeepLink = parseRaftDeepLink(window.location.search);
  const walDeepLink = raftDeepLink ? false : parseWalDeepLink(window.location.search);
  const sympathyDeepLink =
    raftDeepLink || walDeepLink
      ? { kind: "none" as const }
      : parseSympathyDeepLink(window.location.search);
  const presetResult =
    !raftDeepLink && !walDeepLink && sympathyDeepLink.kind === "none"
      ? parseLabPresetQuery(window.location.search)
      : { kind: "none" as const };

  let state: MissionControlState = createInitialState({
    tab: raftDeepLink
      ? "raft_chaos"
      : walDeepLink
        ? "binary_wal"
        : sympathyDeepLink.kind !== "none"
          ? "sympathy_lab"
          : "load_arena",
    docsSection: "arlog",
    traceDrawerOpen: initialTraceDrawerOpenForViewport(window.innerWidth),
    initialSlotA: DEFAULT_SLOT_A_BASELINE,
    initialSympathy: DEFAULT_SYMPATHY_BASELINE,
  });

  const dispatch = (event: StoreEvent): void => {
    state = reduceState(state, event);
    view.scheduleRender(state);
  };

  const wsUrl = resolveWebSocketUrl(window.location);
  const wsClient = new MissionControlWsClient(wsUrl, dispatch);

  const view = new MissionControlView({
    dispatch,
    submitJob: (req) => {
      const res = wsClient.sendCommand({ type: "submit_load_job", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    submitSympathyJob: (req) => {
      const res = wsClient.sendCommand({ type: "submit_sympathy_job", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    walAppend: (req) => {
      const res = wsClient.sendCommand({ type: "wal_append", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    walLookup: (req) => {
      const res = wsClient.sendCommand({ type: "wal_lookup", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    walInspectFrame: (seq) => {
      const res = wsClient.sendCommand({ type: "wal_inspect_frame", payload: { seq } });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    walSimulateFault: (req) => {
      const res = wsClient.sendCommand({ type: "wal_simulate_fault", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    raftAction: (action) => {
      const res = wsClient.sendCommand({ type: "raft_action", payload: action });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    raftReset: (req) => {
      const res = wsClient.sendCommand({ type: "raft_reset", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    raftReplay: (req) => {
      const res = wsClient.sendCommand({ type: "raft_replay", payload: req });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    cancelJob: (jobId) => {
      const res = wsClient.sendCommand({ type: "cancel_queued_job", payload: { job_id: jobId } });
      if (!res.ok) {
        dispatch({ type: "set_notice", notice: { kind: "error", text: res.error } });
      }
    },
    reconnect: () => {
      wsClient.reconnectNow();
    },
  });

  document.title = "Systems Lab — Rust Systems Mission Control | izenberk";
  if (sympathyDeepLink.kind === "valid") {
    view.applySympathyPreset(sympathyDeepLink.request);
    const desc =
      sympathyDeepLink.request.mode === "false_sharing"
        ? `False Sharing (${sympathyDeepLink.request.threads} threads, ${sympathyDeepLink.request.iterations_per_thread.toLocaleString("en-US")} iters/thread)`
        : `AoS vs. SoA (${sympathyDeepLink.request.entity_count.toLocaleString("en-US")} entities, ${sympathyDeepLink.request.passes} passes)`;
    dispatch({
      type: "set_notice",
      notice: {
        kind: "info",
        text: `Loaded Sympathy Lab preset: ${desc}. Click Run Paired A/B Showdown to execute live.`,
      },
    });
  } else if (sympathyDeepLink.kind === "invalid") {
    dispatch({
      type: "set_notice",
      notice: { kind: "warn", text: sympathyDeepLink.detail },
    });
  } else if (presetResult.kind === "valid") {
    view.applyPreset(presetResult.request);
    dispatch({
      type: "set_notice",
      notice: {
        kind: "info",
        text: `Loaded article preset: ${presetResult.request.mode} (${presetResult.request.concurrency} workers, ${presetResult.request.duration_ms} ms, ${presetResult.request.payload_bytes} B). Click Run Load Benchmark to compare against Slot A.`,
      },
    });
  } else if (presetResult.kind === "invalid") {
    dispatch({
      type: "set_notice",
      notice: { kind: "warn", text: presetResult.detail },
    });
  }

  view.scheduleRender(state);
  wsClient.start();
}

bootstrap();
