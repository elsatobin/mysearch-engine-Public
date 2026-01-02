import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { Provider as JotaiProvider } from "jotai";
import { compose } from "@karol-broda/mise";
import { App } from "#/public/App";
import "#/public/global.css";

const queryClient = new QueryClient({
  defaultOptions: {
    queries: {
      refetchOnWindowFocus: false,
    },
  },
});

const Providers = compose(
  StrictMode,
  JotaiProvider,
  [QueryClientProvider, { client: queryClient }],
);

const rootElement = document.getElementById("root");
if (rootElement !== null) {
  const root = createRoot(rootElement);
  root.render(
    <Providers>
      <App />
    </Providers>
  );
}
