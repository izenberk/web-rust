import { MissionControlWsClient, resolveWebSocketUrl } from "./net/wsClient";
import { parseLabPresetQuery } from "./router";
import {
  DEFAULT_SLOT_A_BASELINE,
  createInitialState,
  reduceState,
  type MissionControlState,
  type StoreEvent,
} from "./state/store";
import { MissionControlView } from "./ui/missionControlView";
import { initialTraceDrawerOpenForViewport } from "./ui/responsive";

function bootstrap(): void {
  const presetResult = parseLabPresetQuery(window.location.search);
  let state: MissionControlState = createInitialState({
    tab: "load_arena",
    docsSection: "arlog",
    traceDrawerOpen: initialTraceDrawerOpenForViewport(window.innerWidth),
    initialSlotA: DEFAULT_SLOT_A_BASELINE,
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
  if (presetResult.kind === "valid") {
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
