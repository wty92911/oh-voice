import { useState, useEffect } from "react";
import { listen } from "@tauri-apps/api/event";
import "./App.css";

function App() {
  const [status, setStatus] = useState("Idle");

  useEffect(() => {
    let unlisten: (() => void) | undefined;

    async function setupListener() {
      unlisten = await listen<string>("status_update", (event) => {
        setStatus(event.payload);
      });
    }

    setupListener();

    return () => {
      if (unlisten) unlisten();
    };
  }, []);

  useEffect(() => {
    if (status === "TooShort" || status === "TooQuiet" || status === "Truncated") {
      const timer = setTimeout(() => setStatus("Idle"), 1500);
      return () => clearTimeout(timer);
    }
  }, [status]);

  return (
    <div className="container">
      {status !== "Idle" && status !== "TooShort" && status !== "TooQuiet" && status !== "Truncated" && !status.startsWith("Error") && (
        <div className={`indicator ${status.toLowerCase()}`} />
      )}

      {status === "TooShort" && (
        <div className="toast warning">
          <span className="icon">!</span> Too Short
        </div>
      )}

      {status === "TooQuiet" && (
        <div className="toast warning">
          <span className="icon">🔇</span> Too Quiet
        </div>
      )}

      {status === "Truncated" && (
        <div className="toast info">
          <span className="icon">✂️</span> Auto-truncated
        </div>
      )}
      
      {status.startsWith("Error") && (
        <div className="toast error">
          <span className="icon">×</span> Error
        </div>
      )}
    </div>
  );
}

export default App;
