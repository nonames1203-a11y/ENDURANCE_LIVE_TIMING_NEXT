import React from "react";
import ReactDOM from "react-dom/client";

function FoundationStatus() {
  return (
    <main>
      <h1>Endurance Live Timing</h1>
      <p>Frontend foundation is ready. Legacy timing features are not migrated yet.</p>
    </main>
  );
}

ReactDOM.createRoot(document.getElementById("root")!).render(
  <React.StrictMode>
    <FoundationStatus />
  </React.StrictMode>,
);
