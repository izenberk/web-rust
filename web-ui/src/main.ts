import { MissionControlWsClient, resolveWebSocketUrl } from "./net/wsClient";
import { createInitialState, reduceState, type MissionControlState, type StoreEvent } from "./state/store";
import { MissionControlView } from "./ui/missionControlView";
import { renderProjectOverview } from "./ui/overviewRenderer";

function bootstrap(): void {
  let state: MissionControlState = createInitialState();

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

  renderProjectOverview((tab) => dispatch({ type: "select_tab", tab }));
  view.scheduleRender(state);
  wsClient.start();
}

bootstrap();
