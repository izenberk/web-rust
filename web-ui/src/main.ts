import { MissionControlWsClient, resolveWebSocketUrl } from "./net/wsClient";
import { resolveRoute, routeToPathname } from "./router";
import {
  createInitialState,
  reduceState,
  type ActiveTab,
  type DocsSection,
  type MissionControlState,
  type StoreEvent,
} from "./state/store";
import { ArlogToolkitView } from "./ui/arlogView";
import { ToolsDocsView } from "./ui/docsView";
import { MissionControlView } from "./ui/missionControlView";
import { renderProjectOverview } from "./ui/overviewRenderer";
import { initialTraceDrawerOpenForViewport } from "./ui/responsive";

function titleForRoute(tab: ActiveTab, docsSection: DocsSection): string {
  switch (tab) {
    case "arlog":
      return "arlog v1.1 & Global Agent Skills — Rust Systems Mission Control";
    case "docs":
      switch (docsSection) {
        case "arlog":
          return "arlog v1.1 CLI & MCP Docs — Rust Systems Mission Control";
        case "skills":
          return "Global Agent Skills Docs — Rust Systems Mission Control";
        case "mission_control":
          return "Mission Control Architecture & Ops Docs — Rust Systems Mission Control";
      }
    case "load_arena":
      return "Load Arena — Rust Systems Mission Control";
    case "overview":
      return "Rust Systems Mission Control — Live Telemetry & Tail-Latency Lab";
  }
}

function bootstrap(): void {
  const initialRoute = resolveRoute(window.location.pathname);
  let state: MissionControlState = createInitialState({
    ...initialRoute,
    traceDrawerOpen: initialTraceDrawerOpenForViewport(window.innerWidth),
  });

  const syncBrowserUrl = (prev: MissionControlState, next: MissionControlState, pushHistory: boolean): void => {
    const routeChanged =
      prev.activeTab !== next.activeTab || prev.docsSection !== next.docsSection;
    document.title = titleForRoute(next.activeTab, next.docsSection);

    if (!pushHistory || !routeChanged) {
      return;
    }
    const targetPath = routeToPathname(next.activeTab, next.docsSection);
    if (window.location.pathname !== targetPath) {
      window.history.pushState({ tab: next.activeTab, docsSection: next.docsSection }, "", targetPath);
    }
  };

  const dispatch = (event: StoreEvent): void => {
    const prev = state;
    state = reduceState(state, event);
    const shouldPush = event.type === "select_tab" || event.type === "select_docs_section";
    syncBrowserUrl(prev, state, shouldPush);
    view.scheduleRender(state);
  };

  const wsUrl = resolveWebSocketUrl(window.location);
  const wsClient = new MissionControlWsClient(wsUrl, dispatch);

  const arlogView = new ArlogToolkitView({
    openDocs: (section) => dispatch({ type: "select_docs_section", section }),
    notify: (notice) => dispatch({ type: "set_notice", notice }),
  });

  const docsView = new ToolsDocsView({
    selectSection: (section) => dispatch({ type: "select_docs_section", section }),
    openArlogBundle: () => dispatch({ type: "select_tab", tab: "arlog" }),
    notify: (notice) => dispatch({ type: "set_notice", notice }),
  });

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
    onArlogVisible: () => {
      arlogView.syncManifestOnce();
    },
    onDocsSectionRender: (section) => {
      docsView.setSection(section);
    },
  });

  window.addEventListener("popstate", () => {
    const nextRoute = resolveRoute(window.location.pathname);
    dispatch({ type: "sync_route", tab: nextRoute.tab, docsSection: nextRoute.docsSection });
  });

  document.title = titleForRoute(state.activeTab, state.docsSection);
  renderProjectOverview((tab) => dispatch({ type: "select_tab", tab }));
  view.scheduleRender(state);
  wsClient.start();
}

bootstrap();
