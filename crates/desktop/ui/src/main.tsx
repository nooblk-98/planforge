import "@fontsource-variable/inter";
import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { Tooltip } from "@base-ui/react/tooltip";
import { App } from "./App";
import "./theme.css";

// The web view's own menu (Back, Reload, Print) means nothing in an app. It stays where
// there is text to copy or paste.
document.addEventListener("contextmenu", (e) => {
  const typing = (e.target as Element).closest("input, textarea");
  if (!typing && !window.getSelection()?.toString()) e.preventDefault();
});

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <Tooltip.Provider delay={400}>
      <App />
    </Tooltip.Provider>
  </StrictMode>,
);
