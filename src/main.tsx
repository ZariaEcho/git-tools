import { createRoot } from "react-dom/client";
import { App } from "./App";
import { inTauri } from "./inTauri";
import { createPreviewApi } from "./previewApi";
import { tauriApi } from "./tauriApi";
import "./styles.css";

const root = document.getElementById("root");
if (root) {
  createRoot(root).render(<App api={inTauri() ? tauriApi : createPreviewApi()} />);
}
