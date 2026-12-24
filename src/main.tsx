import React from "react";
import ReactDOM from "react-dom/client";
import { getCurrentWindow } from "@tauri-apps/api/window";
import App from "@/App";
import { Widget } from "@/components/Widget/Widget";

// Both windows load this page; the window's label decides what it renders.
const isWidget = getCurrentWindow().label === "widget";

ReactDOM.createRoot(document.getElementById("root") as HTMLElement).render(
  <React.StrictMode>{isWidget ? <Widget /> : <App />}</React.StrictMode>,
);
