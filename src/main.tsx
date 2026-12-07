import React from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import {StudioTooltip} from "./StudioTools";
import "./style.css";
class ErrorBoundary extends React.Component<
  React.PropsWithChildren,
  { error: boolean }
> {
  state = { error: false };
  static getDerivedStateFromError() {
    return { error: true };
  }
  render() {
    return this.state.error ? (
      <div className="fatal">
        <h1>A interface não pôde continuar.</h1>
        <p>
          Seu último estado salvo permanece no projeto. Feche e reabra o
          StemPilot.
        </p>
      </div>
    ) : (
      this.props.children
    );
  }
}
createRoot(document.getElementById("root")!).render(
  <ErrorBoundary>
    <App />
    <StudioTooltip />
  </ErrorBoundary>,
);

import "./ycs-theme.css";

import "./notebook.css";

import { installColorTokens } from "./color-engine";
import "./color-engine.css";
installColorTokens();

import "./daw-workflow.css";
