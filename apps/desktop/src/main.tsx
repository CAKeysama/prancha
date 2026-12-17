import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
// Fontes da interface, todas embutidas (ver styles/index.css). O navegador só carrega a que estiver em uso.
import "@fontsource-variable/hanken-grotesk/wght.css";
import "@fontsource-variable/atkinson-hyperlegible-next/wght.css";
import "@fontsource-variable/ibm-plex-sans/wght.css";
import "@fontsource/ibm-plex-mono/400.css";
import "./styles/index.css";
import { App } from "./app/App";
import { ErrorBoundary } from "./components/ErrorBoundary";
import { RootFailure } from "./features/diagnostics/Diagnostics";
import { installDiagnostics } from "@prancha/shared/services/diagnostics";

// Falhas fora da renderização vão para o registro local. Uma vez, antes de desenhar.
installDiagnostics();

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    {/* Por fora de todos os provedores: se um deles falhar, ainda há uma tela para recarregar. */}
    <ErrorBoundary scope="app" fallback={() => <RootFailure />}>
      <App />
    </ErrorBoundary>
  </StrictMode>,
);
