// Custom alert dialog — replaces native alert() with styled modal.
// Supports error and success variants with appropriate styling.

import { createSignal, Show } from "solid-js";

type AlertType = "error" | "success" | "info";

const [alertVisible, setAlertVisible] = createSignal(false);
const [alertMessage, setAlertMessage] = createSignal("");
const [alertType, setAlertType] = createSignal<AlertType>("info");

export function showAlert(message: string, type: AlertType = "error") {
  setAlertMessage(message);
  setAlertType(type);
  setAlertVisible(true);
}

export function AlertDialog() {
  function close() {
    setAlertVisible(false);
  }

  const title = () => {
    switch (alertType()) {
      case "error": return "Error";
      case "success": return "Success";
      default: return "Info";
    }
  };

  const borderColor = () => {
    switch (alertType()) {
      case "error": return "#ef4444";
      case "success": return "#22c55e";
      default: return "var(--accent)";
    }
  };

  return (
    <Show when={alertVisible()}>
      <div class="modal-overlay" onClick={(e) => { if (e.target === e.currentTarget) close(); }}>
        <div class="alert-dialog" style={{ "border-top": `3px solid ${borderColor()}` }}>
          <h4 class="alert-title" style={{ color: borderColor() }}>{title()}</h4>
          <p class="alert-message">{alertMessage()}</p>
          <div class="alert-actions">
            <button class="btn-primary alert-ok-btn" onClick={close}>OK</button>
          </div>
        </div>
      </div>
    </Show>
  );
}
