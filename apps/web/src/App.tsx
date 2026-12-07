import * as React from "react";
import { RouterProvider, createBrowserHistory, type RouterHistory } from "@tanstack/react-router";
import type { OrcinusApiClient } from "./api/client";
import type { PolicyLockState, UiSession } from "./api/types";
import type { OrcinusWsClient } from "./api/wsClient";
import { createAppRouter } from "./routes/router";
import { OrcinusAppProvider } from "./state/sessionStore";

export { AppShell, createAppRouter } from "./routes/router";

export interface AppProps {
  readonly history?: RouterHistory;
  readonly apiClient?: OrcinusApiClient;
  readonly wsClient?: OrcinusWsClient;
  readonly initialSession?: UiSession | null;
  readonly initialPolicyLock?: PolicyLockState | null;
  readonly loginEnabled?: boolean;
}

export function App({
  history,
  apiClient,
  wsClient,
  initialSession,
  initialPolicyLock,
  loginEnabled,
}: AppProps = {}): React.ReactElement {
  const [router] = React.useState(() => {
    const resolvedHistory =
      history ?? (typeof window !== "undefined" ? createBrowserHistory() : undefined);
    return createAppRouter(resolvedHistory);
  });

  return (
    <OrcinusAppProvider
      {...(apiClient !== undefined ? { apiClient } : {})}
      {...(wsClient !== undefined ? { wsClient } : {})}
      {...(initialSession !== undefined ? { initialSession } : {})}
      {...(initialPolicyLock !== undefined ? { initialPolicyLock } : {})}
      {...(loginEnabled !== undefined ? { loginEnabled } : {})}
    >
      <RouterProvider router={router} />
    </OrcinusAppProvider>
  );
}

export default App;
